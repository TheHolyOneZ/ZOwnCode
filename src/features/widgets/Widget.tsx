import { isOwn, type PanelId } from "@/lib/arrange";
import { AccountsWidget } from "./AccountsWidget";
import { ChatsWidget } from "./ChatsWidget";
import { ChatUsageWidget } from "./ChatUsageWidget";
import { ClockWidget } from "./ClockWidget";
import { CostWidget } from "./CostWidget";
import { OwnWidget } from "./OwnWidget";
import { TimeWidget } from "./TimeWidget";
import { ToolsWidget } from "./ToolsWidget";

export function Widget({ id }: { id: PanelId }) {
  if (isOwn(id)) return <OwnWidget id={id} />;
  switch (id) {
    case "tools":
      return <ToolsWidget />;
    case "cost":
      return <CostWidget />;
    case "drain":
      return <ChatUsageWidget />;
    case "time":
      return <TimeWidget />;
    case "accounts":
      return <AccountsWidget />;
    case "chats":
      return <ChatsWidget />;
    case "clock":
      return <ClockWidget />;
    default:
      return null;
  }
}
