use std::io::Read;

use crate::error::{AppError, AppResult};

const MAGIC: &[u8; 4] = b"GGUF";
const LONGEST: u64 = 64 * 1024 * 1024;

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Header {
    pub arch: String,
    pub name: String,
    pub context: u64,
    pub blocks: u64,
    pub embed: u64,
    pub heads: u64,
    pub heads_kv: u64,
    pub key_len: u64,
    pub value_len: u64,
    pub full_interval: u64,
    pub sliding: u64,
    pub template: Option<String>,
}

enum Value {
    Number(u64),
    Text(String),
    Average(u64),
    Other,
}

struct Reader<R>(R);

impl<R: Read> Reader<R> {
    fn bytes<const N: usize>(&mut self) -> std::io::Result<[u8; N]> {
        let mut b = [0; N];
        self.0.read_exact(&mut b)?;
        Ok(b)
    }
    fn u32(&mut self) -> std::io::Result<u32> {
        Ok(u32::from_le_bytes(self.bytes()?))
    }
    fn u64(&mut self) -> std::io::Result<u64> {
        Ok(u64::from_le_bytes(self.bytes()?))
    }
    fn skip(&mut self, n: u64) -> std::io::Result<()> {
        let done = std::io::copy(&mut self.0.by_ref().take(n), &mut std::io::sink())?;
        if done < n {
            return Err(std::io::ErrorKind::UnexpectedEof.into());
        }
        Ok(())
    }
    fn text(&mut self) -> std::io::Result<String> {
        let n = self.u64()?;
        if n > LONGEST {
            return Err(std::io::ErrorKind::InvalidData.into());
        }
        let mut b = Vec::new();
        self.0.by_ref().take(n).read_to_end(&mut b)?;
        if (b.len() as u64) < n {
            return Err(std::io::ErrorKind::UnexpectedEof.into());
        }
        Ok(String::from_utf8_lossy(&b).into_owned())
    }
    fn number(&mut self, kind: u32) -> std::io::Result<Option<u64>> {
        Ok(match kind {
            0 | 7 => Some(u64::from(self.bytes::<1>()?[0])),
            2 => Some(u64::from(u16::from_le_bytes(self.bytes()?))),
            4 | 5 => Some(u64::from(self.u32()?)),
            10 | 11 => Some(self.u64()?),
            1 => {
                self.skip(1)?;
                None
            }
            3 => {
                self.skip(2)?;
                None
            }
            6 => {
                self.skip(4)?;
                None
            }
            12 => {
                self.skip(8)?;
                None
            }
            _ => return Err(std::io::ErrorKind::InvalidData.into()),
        })
    }
    fn value(&mut self, kind: u32) -> std::io::Result<Value> {
        match kind {
            8 => Ok(Value::Text(self.text()?)),
            9 => {
                let inner = self.u32()?;
                let count = self.u64()?;
                let mut sum = 0_u64;
                for _ in 0..count {
                    match inner {
                        8 => {
                            let n = self.u64()?;
                            self.skip(n)?;
                        }
                        9 => return Err(std::io::ErrorKind::InvalidData.into()),
                        k => sum = sum.saturating_add(self.number(k)?.unwrap_or(0)),
                    }
                }
                Ok(if inner == 8 || count == 0 {
                    Value::Other
                } else {
                    Value::Average(sum.div_ceil(count))
                })
            }
            k => Ok(self.number(k)?.map_or(Value::Other, Value::Number)),
        }
    }
}

pub fn read(source: impl Read) -> AppResult<Header> {
    let mut r = Reader(source);
    let not_a_model = || AppError::invalid("This isn't a GGUF model file.");
    if &r.bytes::<4>().map_err(|_| not_a_model())? != MAGIC {
        return Err(not_a_model());
    }
    let mut h = Header::default();
    let mut rest = || -> std::io::Result<()> {
        r.u32()?;
        r.u64()?;
        let keys = r.u64()?;
        for _ in 0..keys {
            let key = r.text()?;
            let kind = r.u32()?;
            let value = r.value(kind)?;
            h.take(&key, value);
        }
        Ok(())
    };
    match rest() {
        Ok(()) => {}
        Err(e) if e.kind() == std::io::ErrorKind::UnexpectedEof && !h.arch.is_empty() => {}
        Err(_) => return Err(not_a_model()),
    }
    Ok(h)
}

pub fn open(path: &std::path::Path) -> AppResult<Header> {
    read(std::io::BufReader::with_capacity(
        1 << 20,
        std::fs::File::open(path)?,
    ))
}

impl Header {
    fn take(&mut self, key: &str, value: Value) {
        let n = match &value {
            Value::Number(n) | Value::Average(n) => *n,
            _ => 0,
        };
        match (key, value) {
            ("general.architecture", Value::Text(t)) => self.arch = t,
            ("general.name", Value::Text(t)) => self.name = t,
            ("tokenizer.chat_template", Value::Text(t)) => self.template = Some(t),
            _ => {
                let Some(rest) = key
                    .strip_prefix(self.arch.as_str())
                    .and_then(|k| k.strip_prefix('.'))
                else {
                    return;
                };
                match rest {
                    "context_length" => self.context = n,
                    "block_count" => self.blocks = n,
                    "embedding_length" => self.embed = n,
                    "attention.head_count" => self.heads = n,
                    "attention.head_count_kv" => self.heads_kv = n,
                    "attention.key_length" => self.key_len = n,
                    "attention.value_length" => self.value_len = n,
                    "attention.sliding_window" => self.sliding = n,
                    "full_attention_interval" => self.full_interval = n,
                    _ => {}
                }
            }
        }
    }

    pub fn bytes_per_token(&self) -> u64 {
        let heads = self.heads.max(1);
        let kv = if self.heads_kv == 0 {
            heads
        } else {
            self.heads_kv
        };
        let usual = self.embed / heads;
        let pick = |n: u64| if n == 0 { usual } else { n };
        let layers = self.blocks / self.full_interval.max(1);
        let growing = if self.sliding > 0 {
            layers.div_ceil(6)
        } else {
            layers
        };
        growing.max(1) * kv * (pick(self.key_len) + pick(self.value_len)) * 2
    }

    pub fn thinks(&self) -> bool {
        self.template.as_deref().is_some_and(thinks)
    }

    pub fn calls_tools(&self) -> bool {
        self.template.as_deref().is_some_and(calls_tools)
    }
}

pub fn thinks(template: &str) -> bool {
    [
        "enable_thinking",
        "<think>",
        "reasoning_content",
        "reasoning_effort",
        "<|channel",
    ]
    .iter()
    .any(|k| template.contains(k))
}

pub fn calls_tools(template: &str) -> bool {
    template.contains("tools") || template.contains("tool_call")
}

#[cfg(test)]
pub mod tests {
    use super::*;

    fn text(out: &mut Vec<u8>, t: &str) {
        out.extend((t.len() as u64).to_le_bytes());
        out.extend(t.as_bytes());
    }

    pub fn sample() -> Vec<u8> {
        let mut out = MAGIC.to_vec();
        out.extend(3_u32.to_le_bytes());
        out.extend(0_u64.to_le_bytes());
        out.extend(8_u64.to_le_bytes());
        for (k, v) in [
            ("general.architecture", "qwen35"),
            ("general.name", "Small One"),
        ] {
            text(&mut out, k);
            out.extend(8_u32.to_le_bytes());
            text(&mut out, v);
        }
        for (k, v) in [
            ("qwen35.context_length", 262_144_u32),
            ("qwen35.block_count", 32),
            ("qwen35.attention.head_count_kv", 4),
            ("qwen35.attention.key_length", 256),
        ] {
            text(&mut out, k);
            out.extend(4_u32.to_le_bytes());
            out.extend(v.to_le_bytes());
        }
        text(&mut out, "tokenizer.ggml.tokens");
        out.extend(9_u32.to_le_bytes());
        out.extend(8_u32.to_le_bytes());
        out.extend(2_u64.to_le_bytes());
        text(&mut out, "a");
        text(&mut out, "bc");
        text(&mut out, "tokenizer.chat_template");
        out.extend(8_u32.to_le_bytes());
        text(&mut out, "{% if tools %}<think>");
        out
    }

    #[test]
    fn reads_what_matters_and_stops_at_a_cut() {
        let whole = sample();
        let h = read(whole.as_slice()).unwrap();
        assert_eq!((h.arch.as_str(), h.name.as_str()), ("qwen35", "Small One"));
        assert_eq!((h.context, h.blocks), (262_144, 32));
        assert!(h.thinks() && h.calls_tools());
        assert_eq!(h.bytes_per_token(), 32 * 4 * 256 * 2);

        let cut = read(&whole[..whole.len() - 40]).unwrap();
        assert_eq!(cut.context, 262_144);
        assert!(cut.template.is_none());
        assert!(read(&b"PK\x03\x04 not a model"[..]).is_err());
        assert!(read(&b""[..]).is_err());
    }
}
