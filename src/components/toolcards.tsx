import type { ReactNode } from "react";
import type { ToolCallView } from "./ToolCallCard";
import { calledToolExtra } from "./CalledTool";
import { artifactCardExtra } from "./artifacts/ArtifactCardExtra";
import { readSourceExtra, searchHitsExtra } from "./sources/SearchHits";
import { terminalCardExtra } from "./TerminalCard";
import { searchFallbackExtra } from "./sources/SearchFallback";
import { mediaRunCardExtra } from "./MediaRunCard";

/**
 * What a feature adds to the card of its own tools, by tool name: a button that opens the
 * artifact a call made, the sources a search found, a link to a full log. The card shows
 * it under its header. Arguments and results come from the model and from tools: render
 * them as plain text only.
 *
 * One entry per tool. Each feature adds its own lines and nothing else.
 */
export const TOOL_CARD_EXTRAS: Record<string, (call: ToolCallView) => ReactNode> = {
  // A tool run through `call_tool` shows what it shows when it is called directly.
  call_tool: (call) => calledToolExtra(call, TOOL_CARD_EXTRAS),
  // An artifact the call saved: "Open artifact" shows it in the panel beside the chat.
  create_artifact: artifactCardExtra,
  update_artifact: artifactCardExtra,
  // The sources a search found (number, title, site); a click shows one in the panel.
  // [0.4.0 A6] and, when the service turned the search away, the other services to try.
  web_search: (call) => (
    <>
      {searchHitsExtra(call)}
      {searchFallbackExtra(call)}
    </>
  ),
  read_source: readSourceExtra,
  // [0.6.5 C1.7b] Library passages found or expanded: chips link to the Sources tab.
  search_library: searchHitsExtra,
  read_passage: readSourceExtra,
  // [0.7.0 C6] Chat-started local pictures, video clips, and voice clips.
  make_picture: mediaRunCardExtra,
  make_clip: mediaRunCardExtra,
  make_voice_clip: mediaRunCardExtra,
  // [0.4.0 A6] A running command can be ended on its own, without ending the reply.
  run_command: terminalCardExtra,
};
