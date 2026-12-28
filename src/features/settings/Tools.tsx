import { McpServers } from "./McpServers";
import { Group, Header } from "./parts";
import { WebSearch } from "./WebSearch";

export function Tools() {
  return (
    <>
      <Header
        title="Tools"
        sub="What every model can use besides your files and commands, in Agent and in Native mode. Changes count right away, also in chats that are working. It asks before using these, unless you allowed it or the chat is in Full auto."
      />
      <Group title="Web search">
        <WebSearch />
      </Group>
      <Group title="MCP servers" hint="GitHub, databases, browsers and more">
        <McpServers />
      </Group>
    </>
  );
}
