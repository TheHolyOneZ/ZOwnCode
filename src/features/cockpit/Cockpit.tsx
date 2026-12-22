import { useActiveChat, useChats, useModel } from "@/stores/chats";
import { Limits } from "./Limits";
import { Idle, Run } from "./Run";

export function Cockpit() {
  const chat = useActiveChat();
  const draft = useChats((s) => s.draft.model);
  const model = useModel(chat?.model ?? draft);
  return (
    <div className="pointer-events-none absolute inset-0 z-[5]">
      <aside aria-label="Limits" className="cockpit-side left-0">
        <div className="cockpit-face">
          <Limits model={model} />
        </div>
      </aside>
      <aside aria-label="This run" className="cockpit-side right-0">
        <div className="cockpit-face">
          {chat ? <Run key={chat.id} chat={chat} model={model} /> : <Idle />}
        </div>
      </aside>
    </div>
  );
}
