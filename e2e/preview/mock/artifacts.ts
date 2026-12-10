// The artifacts the mocked backend holds for `?artifacts=1` (0.5.0 B21.2): documents only, so the
// Panel's Artifacts tab draws them itself and needs no preview frame. Chat 7 ("Refactor the
// download queue") holds three, with versions to step through; chat 6 ("Lisbon in March") holds
// two. Without the flag the Artifacts tab is empty, as it was before.
//
// The list answers newest change first, as the app's does. A chat the mock holds nothing for, and
// an id or version it does not hold, answer as the app does (a list with nothing in it; the
// `not_found` error).
import type { ArtifactDetail, ArtifactDto } from "../../../src/components/artifacts/types";

const minutes = (n: number) => n * 60_000;
/** When the page was loaded, so "3 min ago" stays "3 min ago" for the length of a run. */
const LOADED = Date.now();

interface Seed {
  id: number;
  title: string;
  /** How long ago it was last changed. */
  ago: number;
  /** The text of each version, oldest first. */
  versions: string[];
}

const SEEDS: Record<number, Seed[]> = {
  7: [
    {
      id: 41,
      title: "Download queue: design notes",
      ago: minutes(3),
      versions: [
        "# Download queue\n\nA first sketch: one loop that takes the next file and fetches it.",
        "# Download queue\n\nTwo workers take files from a list. A file that fails goes to the back of the list.\n\n- Two at a time\n- Pause and resume keep the part already fetched",
        "# Download queue: design notes\n\nThe queue keeps a list of files and a small number of workers.\n\n## Rules\n\n- Two files are fetched at a time.\n- A file that fails goes back in the list after a pause that doubles each time.\n- Pause and Resume keep the part already fetched.\n\n## Still open\n\nWhat the queue does when the disk is full.",
      ],
    },
    {
      id: 40,
      title: "Retry rules",
      ago: minutes(40),
      versions: [
        "# Retry rules\n\nTry a failed file again three times.",
        "# Retry rules\n\nTry a failed file again up to five times.\n\n1. Wait 2 seconds\n2. Wait 4 seconds\n3. Wait 8 seconds\n4. Wait 16 seconds\n5. Give up and say why",
      ],
    },
    {
      id: 38,
      title: "Test plan",
      ago: minutes(125),
      versions: ["# Test plan\n\n- A file that downloads whole\n- A file that stops half way\n- A file the server refuses\n- Pause, then Resume"],
    },
  ],
  6: [
    {
      id: 52,
      title: "Packing list",
      ago: minutes(20),
      versions: ["# Packing list\n\n- Comfortable shoes\n- A light rain jacket\n- A metro card"],
    },
    {
      id: 47,
      title: "Four-day plan",
      ago: minutes(90),
      versions: [
        "# Four days in Lisbon\n\nDay 1: Alfama on foot.",
        "# Four days in Lisbon\n\n1. Alfama on foot\n2. Belem and the river\n3. A day trip to Sintra\n4. Slow morning, then Bairro Alto",
      ],
    },
  ],
};

function dto(chatId: number, seed: Seed): ArtifactDto {
  return {
    id: seed.id,
    chatId,
    title: seed.title,
    kind: "markdown",
    versions: seed.versions.length,
    latestVersion: seed.versions.length,
    createdAt: LOADED - seed.ago - minutes(30),
    updatedAt: LOADED - seed.ago,
  };
}

export const notFound = (what: string) => ({
  code: "not_found",
  message: `There is no such ${what}.`,
  nextStep: "",
  details: what,
});

/** `list_artifacts`: the chat's artifacts, the newest change first. */
export function listArtifacts(chatId: number): ArtifactDto[] {
  return (SEEDS[chatId] ?? []).map((seed) => dto(chatId, seed));
}

/** `get_artifact`: one artifact with the text of a version (the newest when `version` is null). */
export function getArtifact(chatId: number, id: number, version: number | null): ArtifactDetail {
  const seed = (SEEDS[chatId] ?? []).find((s) => s.id === id);
  if (!seed) throw notFound("artifact");
  const shown = version ?? seed.versions.length;
  const content = seed.versions[shown - 1];
  if (content === undefined) throw notFound("version");
  return {
    artifact: dto(chatId, seed),
    versions: seed.versions.map((text, i) => ({
      version: i + 1,
      author: "model" as const,
      note: null,
      createdAt: LOADED - seed.ago - minutes(seed.versions.length - 1 - i),
      bytes: text.length,
    })),
    version: shown,
    content,
    framed: false,
  };
}
