import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, fireEvent, render, screen } from "@testing-library/react";
import type { SkillList } from "../lib/types";

const ipcMock = vi.hoisted(() => ({
  listSkills: vi.fn<() => Promise<SkillList>>(),
  deleteSkill: vi.fn<(name: string) => Promise<void>>(async () => undefined),
  getSkillSource: vi.fn(async (folder: string) => `source of ${folder}`),
  saveSkill: vi.fn<(folder: string, text: string, isNew: boolean) => Promise<string[]>>(async () => []),
}));
vi.mock("../lib/ipc", () => ipcMock);

const { SkillsSettings } = await import("./SkillsSettings");

describe("Settings → Skills", () => {
  afterEach(cleanup);

  // A skill folder from somewhere else can be named with a right-to-left override; its path
  // must not read reversed.
  it("shows folder paths with hidden and right-to-left characters as codes", async () => {
    ipcMock.listSkills.mockResolvedValue({
      skills: [],
      problems: [{ path: "/home/u/.agents/skills/X-\u202Elmth.gnp", error: "name must be 1–64 characters" }],
      sharedEnabled: true,
      sharedPath: "/home/u/.agents/\u202Eslliks",
      folder: "/home/u/skills",
    });
    await act(async () => {
      render(<SkillsSettings />);
    });
    const problem = screen.getByText("/home/u/.agents/skills/X-\\u{202E}lmth.gnp");
    expect(problem.tagName).toBe("BDI");
    expect(problem.getAttribute("dir")).toBe("ltr");
    const shared = screen.getByText("/home/u/.agents/\\u{202E}slliks");
    expect(shared.tagName).toBe("BDI");
    expect(new XMLSerializer().serializeToString(document.body)).not.toContain("\u202E");
  });

  // A broken SKILL.md gives a YAML error of several lines with a snippet of the file
  // (tools::skills::parse, SkillError::Yaml). Its lines stay lines, not \u{000A} codes, while
  // a right-to-left override copied from the file into the snippet still shows as a code.
  it("keeps the lines of a YAML error and shows hidden characters in it as codes", async () => {
    const error =
      "the frontmatter is not valid YAML: error: line 3 column 4: illegal placement of ':' indicator\n" +
      " --> <input>:3:4\r\n" +
      "  |\n" +
      "1 | name: a\u202Etxt\n" +
      "2 | description: [unclosed\n" +
      "3 | foo:\t: :\n" +
      "  |    ^ illegal placement of ':' indicator";
    ipcMock.listSkills.mockResolvedValue({
      skills: [],
      problems: [{ path: "/home/u/skills/a", error }],
      sharedEnabled: false,
      sharedPath: "/home/u/.agents/skills",
      folder: "/home/u/skills",
    });
    await act(async () => {
      render(<SkillsSettings />);
    });
    const item = screen.getByText("/home/u/skills/a").closest("li") as HTMLElement;
    const text = item.textContent ?? "";
    expect(text).not.toContain("\\u{000A}");
    expect(text).not.toContain("\\u{000D}");
    expect(text).toContain("1 | name: a\\u{202E}txt\n2 | description: [unclosed");
    expect(text).toContain("illegal placement of ':' indicator\n --> <input>:3:4\n  |\n");
    expect(new XMLSerializer().serializeToString(item)).not.toContain("\u202E");
    // The browser keeps the line breaks rather than folding them into spaces.
    const message = screen.getByText(/the frontmatter is not valid YAML/);
    expect(message.className).toContain("whitespace-pre-line");
  });
});

// In the app the box is tauri-plugin-dialog's: window.confirm returns a Promise of the answer,
// not the answer. Delete waits for it.
describe("Settings → Skills: deleting a skill", () => {
  beforeEach(() => {
    ipcMock.deleteSkill.mockClear();
    ipcMock.listSkills.mockResolvedValue({
      skills: [
        {
          name: "tidy-notes",
          description: "Tidies notes.",
          dir: "/home/u/skills/tidy-notes",
          enabled: true,
          shared: false,
          license: null,
          compatibility: null,
          allowedTools: [],
          warnings: [],
        },
      ],
      problems: [],
      sharedEnabled: false,
      sharedPath: "/home/u/.agents/skills",
      folder: "/home/u/skills",
    });
  });
  afterEach(() => {
    cleanup();
    vi.restoreAllMocks();
  });

  it("keeps the skill when the app's confirm box is answered Cancel", async () => {
    const confirm = vi.spyOn(window, "confirm").mockResolvedValue(false);
    await act(async () => {
      render(<SkillsSettings />);
    });
    await act(async () => {
      fireEvent.click(screen.getByRole("button", { name: "Delete tidy-notes" }));
    });
    expect(confirm).toHaveBeenCalledWith("Delete the skill tidy-notes and its folder?");
    expect(ipcMock.deleteSkill).not.toHaveBeenCalled();
  });

  it("deletes the skill once when the app's confirm box is answered OK", async () => {
    const confirm = vi.spyOn(window, "confirm").mockResolvedValue(true);
    await act(async () => {
      render(<SkillsSettings />);
    });
    await act(async () => {
      fireEvent.click(screen.getByRole("button", { name: "Delete tidy-notes" }));
    });
    expect(confirm).toHaveBeenCalledTimes(1);
    expect(ipcMock.deleteSkill).toHaveBeenCalledTimes(1);
    expect(ipcMock.deleteSkill).toHaveBeenCalledWith("tidy-notes");
  });
});

describe("Settings → Skills: another skill chosen while the editor is open", () => {
  const skill = (name: string) => ({
    name,
    description: "",
    dir: `/home/u/skills/${name}`,
    enabled: true,
    shared: false,
    license: null,
    compatibility: null,
    allowedTools: [],
    warnings: [],
  });
  const press = (name: string) =>
    act(async () => {
      fireEvent.click(screen.getByRole("button", { name }));
    });
  const source = () => (screen.getByRole("textbox", { name: "SKILL.md" }) as HTMLTextAreaElement).value;
  beforeEach(() => {
    ipcMock.saveSkill.mockClear();
    ipcMock.listSkills.mockResolvedValue({
      skills: [skill("alpha"), skill("beta")],
      problems: [],
      sharedEnabled: false,
      sharedPath: "/home/u/.agents/skills",
      folder: "/home/u/skills",
    });
  });
  afterEach(cleanup);

  it("saves the skill the heading names, in its own folder", async () => {
    await act(async () => {
      render(<SkillsSettings />);
    });
    await press("Edit alpha");
    expect(source()).toBe("source of alpha");
    await press("Edit beta");
    expect(source()).toBe("source of beta");
    await press("Save");
    expect(ipcMock.saveSkill).toHaveBeenCalledWith("beta", "source of beta", false);
  });

  it("starts a new skill from the template, not from the skill that was open", async () => {
    await act(async () => {
      render(<SkillsSettings />);
    });
    await press("Edit alpha");
    await press("New skill");
    expect(source()).toContain("name: my-skill");
    expect((screen.getByRole("textbox", { name: /Folder name/ }) as HTMLInputElement).value).toBe("");
    // And from an empty new skill, another one can be saved.
    await press("Edit beta");
    expect((screen.getByRole("button", { name: "Save" }) as HTMLButtonElement).disabled).toBe(false);
  });
});
