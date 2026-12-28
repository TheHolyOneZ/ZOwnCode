use super::mic::RATE;

const FRAME: usize = RATE as usize * 30 / 1000;
const QUIET: usize = 24;
const LEAD: usize = 10;
const SPOKEN: usize = 8;
const LONGEST: usize = 830;
const LEAST: f32 = 0.0045;
const ABOVE: f32 = 2.8;

pub struct Cutter {
    rest: Vec<f32>,
    held: Vec<f32>,
    floor: f32,
    loud: usize,
    quiet: usize,
    pub level: f32,
}

impl Default for Cutter {
    fn default() -> Self {
        Self {
            rest: Vec::new(),
            held: Vec::new(),
            floor: 0.003,
            loud: 0,
            quiet: 0,
            level: 0.0,
        }
    }
}

fn strength(frame: &[f32]) -> f32 {
    (frame.iter().map(|s| s * s).sum::<f32>() / frame.len().max(1) as f32).sqrt()
}

impl Cutter {
    pub fn push(&mut self, sound: &[f32]) -> Vec<Vec<f32>> {
        self.rest.extend_from_slice(sound);
        let mut out = Vec::new();
        let whole = self.rest.len() / FRAME * FRAME;
        let ready: Vec<f32> = self.rest.drain(..whole).collect();
        for frame in ready.chunks(FRAME) {
            let now = strength(frame);
            self.level = now;
            let speaks = now > LEAST.max(self.floor * ABOVE);
            let pull = match (now < self.floor, speaks) {
                (true, _) => 0.2,
                (false, true) => 0.0004,
                (false, false) => 0.02,
            };
            self.floor += (now - self.floor) * pull;
            self.held.extend_from_slice(frame);
            if speaks {
                self.loud += 1;
                self.quiet = 0;
            } else {
                self.quiet += 1;
            }
            if self.loud == 0 {
                let keep = LEAD * FRAME;
                if self.held.len() > keep {
                    self.held.drain(..self.held.len() - keep);
                }
                continue;
            }
            let long = self.held.len() / FRAME >= LONGEST;
            if self.quiet >= QUIET || long {
                out.extend(self.take(long && self.quiet == 0));
            }
        }
        out
    }

    fn take(&mut self, cut_at_a_pause: bool) -> Option<Vec<f32>> {
        let mut sound = std::mem::take(&mut self.held);
        let enough = self.loud >= SPOKEN;
        self.loud = 0;
        self.quiet = 0;
        if cut_at_a_pause {
            let frames = sound.len() / FRAME;
            let calm = (frames * 2 / 3..frames)
                .min_by(|a, b| {
                    let of = |i: &usize| strength(&sound[i * FRAME..(i + 1) * FRAME]);
                    of(a).total_cmp(&of(b))
                })
                .unwrap_or(frames);
            self.held = sound.split_off(calm * FRAME);
            self.loud = self.held.len() / FRAME;
        }
        enough.then_some(sound)
    }

    pub fn finish(&mut self) -> Option<Vec<f32>> {
        let rest = std::mem::take(&mut self.rest);
        self.held.extend(rest);
        if self.loud == 0 {
            self.held.clear();
            return None;
        }
        self.loud = self.loud.max(3);
        let sound = std::mem::take(&mut self.held);
        let enough = self.loud >= 3;
        *self = Self {
            floor: self.floor,
            ..Self::default()
        };
        enough.then_some(sound)
    }
}
