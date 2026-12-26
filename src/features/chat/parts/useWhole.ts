import { useContext, useEffect, useState } from "react";
import { ipc } from "@/lib/ipc";
import type { ToolCall } from "@/lib/types";
import { MessageCtx } from "./PlanCard";

const MOST = 60;
const known = new Map<string, ToolCall>();

const keyOf = (messageId: string, call: ToolCall) => `${messageId}/${call.id}/${call.status}`;

function remember(key: string, call: ToolCall) {
  known.set(key, call);
  if (known.size > MOST) known.delete(known.keys().next().value as string);
}

export async function wholeCall(messageId: string, call: ToolCall): Promise<ToolCall> {
  if (!call.cut) return call;
  const key = keyOf(messageId, call);
  const old = known.get(key);
  if (old) return old;
  const whole = await ipc.wholeCall(messageId, call.id);
  remember(key, whole);
  return whole;
}

export function useWhole(call: ToolCall, wanted: boolean): ToolCall {
  const messageId = useContext(MessageCtx)?.messageId;
  const key = messageId && call.cut ? keyOf(messageId, call) : undefined;
  const [found, setFound] = useState<{ key: string; call: ToolCall }>();
  useEffect(() => {
    if (!wanted || !key || !messageId || known.has(key)) return;
    let gone = false;
    wholeCall(messageId, call)
      .then((whole) => !gone && setFound({ key, call: whole }))
      .catch(() => {});
    return () => {
      gone = true;
    };
  }, [wanted, key, messageId, call]);
  if (!wanted || !key) return call;
  return known.get(key) ?? (found?.key === key ? found.call : call);
}
