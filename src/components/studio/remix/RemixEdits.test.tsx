// [1.1.0 V8] Remix: an ingredient and the project renamed in place, an ingredient's role, Clear,
// and a visual bible with changes that are not saved.
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, createEvent, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { Tooltip } from "radix-ui";
import { useRemix } from "../../../store/remix";
import { useStudio } from "../../../store/studio";
import type { RemixIngredient, RemixProject, RemixProjectFull } from "../types";

const ipc = vi.hoisted(() => ({
  isTauri: () => true,
  listDownloads: vi.fn().mockResolvedValue([]),
  onDownloadProgress: vi.fn().mockResolvedValue(() => undefined),
  hubTokenStatus: vi.fn().mockResolvedValue({ saved: false, account: null }),
}));
vi.mock("../../../lib/ipc", () => ipc);
vi.mock("../api");

const api = await import("../api");
const { RemixView } = await import("./RemixView");

const INITIAL_STUDIO = useStudio.getState();
const INITIAL_REMIX = useRemix.getState();

const ingredient = (
  id: string,
  name: string,
  kind: RemixIngredient["kind"],
  role: RemixIngredient["role"],
): RemixIngredient => ({
  id,
  projectId: "p1",
  kind,
  role,
  name,
  refSha256: id.padEnd(64, "0"),
  mime: kind === "image" ? "image/png" : kind === "video" ? "video/webm" : "audio/wav",
  outputId: null,
  createdAt: 1,
});

const CAST = [
  ingredient("maya", "Maya", "image", "character"),
  ingredient("walk", "Walk", "video", "motion"),
  ingredient("score", "Score", "audio", "audio"),
];

const project = (id: string, name: string, visualBible: string): RemixProject => ({
  id,
  name,
  visualBible,
  aspectRatio: "16:9",
  createdAt: 1,
  updatedAt: 1,
});

const PROJECTS: RemixProject[] = [project("p1", "Cyber Noir", "rain and neon"), project("p2", "Desert", "")];

const full = (p: RemixProject, ingredients: RemixIngredient[] = []): RemixProjectFull => ({
  project: { ...p },
  ingredients: ingredients.map((i) => ({ ...i })),
  clips: [],
});

/** What the backend answers to a change of a project: the text trimmed, as it saves it. */
function updated(id: string, patch: { name?: string; visualBible?: string; aspectRatio?: string }): RemixProject {
  const trimmed = Object.fromEntries(Object.entries(patch).map(([k, v]) => [k, v.trim()]));
  return { ...PROJECTS.find((p) => p.id === id)!, ...trimmed };
}

const FAILURE = { code: "invalid", message: "That could not be saved.", nextStep: "Try again.", details: "" };

beforeEach(() => {
  vi.clearAllMocks();
  useStudio.setState(INITIAL_STUDIO, true);
  useRemix.setState(INITIAL_REMIX, true);
  vi.mocked(api.studioRefBytes).mockResolvedValue(new ArrayBuffer(8));
  vi.mocked(api.studioRemixListProjects).mockResolvedValue([full(PROJECTS[0]!, CAST), full(PROJECTS[1]!)]);
  vi.mocked(api.studioRemixUpdateProject).mockImplementation(async (id, patch) => updated(id, patch));
  vi.mocked(api.studioRemixUpdateIngredient).mockImplementation(async (id, patch) => ({
    ...CAST.find((i) => i.id === id)!,
    ...patch,
  }));
  vi.mocked(api.studioRemixDeleteProject).mockResolvedValue(undefined);
  vi.mocked(api.studioRemixCreateProject).mockImplementation(async (name) => full(project("p3", name, "")));
});

afterEach(cleanup);

async function show() {
  const view = render(
    <Tooltip.Provider>
      <RemixView />
    </Tooltip.Provider>,
  );
  await screen.findByText("@Maya");
  return view;
}

async function press(element: HTMLElement) {
  await act(async () => {
    fireEvent.click(element);
  });
}

/** A key pressed in `element`: whether it was claimed, and whether the window behind saw it. */
function pressKey(element: HTMLElement, key: string) {
  const behind = vi.fn();
  window.addEventListener("keydown", behind);
  const event = createEvent.keyDown(element, { key });
  act(() => {
    fireEvent(element, event);
  });
  window.removeEventListener("keydown", behind);
  return { claimed: event.defaultPrevented, reachedBehind: behind.mock.calls.length > 0 };
}

const card = (id: string) => document.querySelector<HTMLElement>(`[data-remix-ingredient="${id}"]`)!;
const button = (name: string | RegExp) => screen.getByRole<HTMLButtonElement>("button", { name });
const textbox = (name: string) => screen.getByRole<HTMLInputElement>("textbox", { name });
const prompt = () => textbox("Shot prompt").value;

/** Opens `name`'s rename box and types `next` into it. */
function typeName(name: string, next: string) {
  fireEvent.click(button(`Rename ${name}`));
  const box = textbox(`New name for ${name}`);
  fireEvent.change(box, { target: { value: next } });
  return box;
}

const enter = async (box: HTMLElement) => {
  await act(async () => {
    fireEvent.keyDown(box, { key: "Enter" });
  });
};

describe("renaming an ingredient", () => {
  it("opens with the name selected, and Enter saves it and goes back to the button", async () => {
    await show();
    fireEvent.click(button("Rename Maya"));
    const box = textbox("New name for Maya");
    expect(box.value).toBe("Maya");
    expect(document.activeElement).toBe(box);
    expect([box.selectionStart, box.selectionEnd]).toEqual([0, 4]);
    fireEvent.change(box, { target: { value: "  Mia " } });
    await enter(box);
    expect(api.studioRemixUpdateIngredient).toHaveBeenCalledTimes(1);
    expect(api.studioRemixUpdateIngredient).toHaveBeenCalledWith("maya", { name: "Mia" });
    expect(screen.queryByRole("textbox", { name: "New name for Maya" })).toBeNull();
    within(card("maya")).getByText("@Mia");
    expect(document.activeElement).toBe(button("Rename Mia"));
  });

  it("is saved by leaving the box, and only once after Enter too", async () => {
    await show();
    const box = typeName("Maya", "Mia");
    await act(async () => {
      fireEvent.blur(box);
    });
    expect(api.studioRemixUpdateIngredient).toHaveBeenCalledTimes(1);
    within(card("maya")).getByText("@Mia");

    const again = typeName("Walk", "Run");
    await act(async () => {
      fireEvent.keyDown(again, { key: "Enter" });
      fireEvent.blur(again);
    });
    expect(api.studioRemixUpdateIngredient).toHaveBeenCalledTimes(2);
  });

  // Rust refuses a longer name after Enter, and what was typed would be gone.
  it("takes no more letters than the app keeps", async () => {
    await show();
    fireEvent.click(button("Rename Maya"));
    expect(textbox("New name for Maya").maxLength).toBe(80);
    fireEvent.keyDown(textbox("New name for Maya"), { key: "Escape" });
    fireEvent.click(button("Rename project"));
    expect(textbox("Project name").maxLength).toBe(120);
  });

  // A double-click: the second press lands where the pencil was, and must not take the focus out
  // of the box, which would end it again.
  it.each(["Rename Maya", "Rename project"])("stays open after a double-click on %s", async (name) => {
    await show();
    const pencil = button(name);
    fireEvent.click(pencil, { detail: 1 });
    // Still where it was, out of sight and out of the Tab order, so the press lands on it.
    expect(pencil.isConnected).toBe(true);
    expect([pencil.getAttribute("aria-hidden"), pencil.tabIndex]).toEqual(["true", -1]);
    const second = createEvent.mouseDown(pencil, { detail: 2 });
    fireEvent(pencil, second);
    expect(second.defaultPrevented).toBe(true);
  });

  it("is given up with Esc, which reaches nothing behind the box", async () => {
    await show();
    const box = typeName("Maya", "Mia");
    expect(pressKey(box, "Escape")).toEqual({ claimed: true, reachedBehind: false });
    expect(screen.queryByRole("textbox", { name: "New name for Maya" })).toBeNull();
    expect(api.studioRemixUpdateIngredient).not.toHaveBeenCalled();
    within(card("maya")).getByText("@Maya");
    expect(document.activeElement).toBe(button("Rename Maya"));
  });

  it("keeps the old name for an empty box or an unchanged name", async () => {
    await show();
    for (const next of ["   ", "Maya", " Maya "]) {
      await enter(typeName("Maya", next));
      within(card("maya")).getByText("@Maya");
    }
    expect(api.studioRemixUpdateIngredient).not.toHaveBeenCalled();
  });

  it("is not saved by the Enter that ends an input method's composing", async () => {
    await show();
    const box = typeName("Maya", "Mi");
    fireEvent.keyDown(box, { key: "Enter", isComposing: true });
    fireEvent.keyDown(box, { key: "Enter", keyCode: 229 });
    expect(textbox("New name for Maya")).toBe(box);
    expect(api.studioRemixUpdateIngredient).not.toHaveBeenCalled();
  });

  it("says why when it cannot be saved, and the old name is back", async () => {
    vi.mocked(api.studioRemixUpdateIngredient).mockRejectedValue(FAILURE);
    await show();
    await enter(typeName("Maya", "Mia"));
    screen.getByText(FAILURE.message);
    within(card("maya")).getByText("@Maya");
  });

  it("says when the prompt still names the old one, and leaves the prompt as written", async () => {
    await show();
    fireEvent.change(textbox("Shot prompt"), { target: { value: "@Maya walks" } });
    await enter(typeName("Maya", "Mia"));
    screen.getByText("Your prompt still says @Maya. That ingredient is now @Mia.");
    expect(prompt()).toBe("@Maya walks");
  });

  it("says nothing when the prompt does not name it", async () => {
    await show();
    fireEvent.change(textbox("Shot prompt"), { target: { value: "A walk in the rain" } });
    await enter(typeName("Maya", "Mia"));
    expect(screen.queryByText(/Your prompt still says/)).toBeNull();
  });
});

async function openRole(name: string) {
  const trigger = button(name);
  await act(async () => {
    fireEvent.pointerDown(trigger, { button: 0, ctrlKey: false });
    fireEvent.click(trigger);
  });
}

const roles = () => screen.getAllByRole("menuitemradio").map((item) => item.textContent);

describe("an ingredient's role", () => {
  it("is chosen from the roles that suit a picture, and saved", async () => {
    await show();
    await openRole("Role of Maya: Character");
    expect(roles()).toEqual(["Character", "Location", "Prop", "Style"]);
    expect(screen.getByRole("menuitemradio", { name: "Character" }).getAttribute("aria-checked")).toBe("true");
    await press(screen.getByRole("menuitemradio", { name: "Location" }));
    expect(api.studioRemixUpdateIngredient).toHaveBeenCalledWith("maya", { role: "location" });
    button("Role of Maya: Location");
  });

  it("can be motion for a clip, and choosing the one it has saves nothing", async () => {
    await show();
    await openRole("Role of Walk: Motion");
    expect(roles()).toEqual(["Character", "Location", "Prop", "Style", "Motion"]);
    await press(screen.getByRole("menuitemradio", { name: "Motion" }));
    expect(api.studioRemixUpdateIngredient).not.toHaveBeenCalled();
  });

  it("is only audio for a sound, with no menu", async () => {
    await show();
    expect(screen.queryByRole("button", { name: /^Role of Score/ })).toBeNull();
    within(card("score")).getByText("Audio");
  });

  it("keeps the keyboard in the bin when the new role takes the card out of the filter", async () => {
    await show();
    const filter = button("Character");
    fireEvent.click(filter);
    await openRole("Role of Maya: Character");
    await press(screen.getByRole("menuitemradio", { name: "Location" }));
    expect(card("maya")).toBeNull();
    await waitFor(() => expect(document.activeElement).toBe(filter));
  });

  it("says why when it cannot be saved, and stays as it was", async () => {
    vi.mocked(api.studioRemixUpdateIngredient).mockRejectedValue(FAILURE);
    await show();
    await openRole("Role of Maya: Character");
    await press(screen.getByRole("menuitemradio", { name: "Prop" }));
    screen.getByText(FAILURE.message);
    button("Role of Maya: Character");
  });
});

describe("Clear", () => {
  it("takes every ingredient out of the next shot, and leaves the prompt as written", async () => {
    await show();
    expect(screen.queryByRole("button", { name: "Clear" })).toBeNull();
    await press(button(/@Maya/));
    await press(button(/@Walk/));
    screen.getByText("2 active");
    await press(button("Clear"));
    expect(useRemix.getState().activeIngredientIds).toEqual([]);
    expect(screen.queryByText("2 active")).toBeNull();
    expect(screen.queryByRole("button", { name: "Clear" })).toBeNull();
    expect(prompt()).toBe("@Maya @Walk ");
    // The focus stays in the bin, on its first card.
    expect(document.activeElement).toBe(button(/@Maya/));
  });
});

function typeProjectName(next: string) {
  fireEvent.click(button("Rename project"));
  const box = textbox("Project name");
  fireEvent.change(box, { target: { value: next } });
  return box;
}

const chosen = () => screen.getByRole("combobox", { name: "Remix project" }).textContent;

describe("renaming the project", () => {
  it("is done where the name stands, with Enter", async () => {
    await show();
    fireEvent.click(button("Rename project"));
    const box = textbox("Project name");
    expect(box.value).toBe("Cyber Noir");
    expect(screen.queryByRole("combobox", { name: "Remix project" })).toBeNull();
    fireEvent.change(box, { target: { value: "Neon City" } });
    await enter(box);
    expect(api.studioRemixUpdateProject).toHaveBeenCalledTimes(1);
    expect(api.studioRemixUpdateProject).toHaveBeenCalledWith("p1", { name: "Neon City" });
    expect(chosen()).toContain("Neon City");
    expect(document.activeElement).toBe(button("Rename project"));
  });

  // A width or a height that followed the name moved the whole bar as the box opened or closed,
  // and the first press on a button of it was then lost. (The preview screen `v8-new-long-name`
  // measures it; jsdom lays nothing out.)
  it("keeps one width and one line, however long the name, box open or not", async () => {
    await show();
    const picker = button("Rename project").previousElementSibling as HTMLElement;
    expect(picker.contains(screen.getByRole("combobox", { name: "Remix project" }))).toBe(true);
    const width = picker.className;
    expect(width.split(" ")).toContain("w-60");
    expect(width).toContain("[&_button>span:first-child]:truncate");
    fireEvent.click(button("Rename project"));
    expect(picker.contains(textbox("Project name"))).toBe(true);
    expect(picker.className).toBe(width);
  });

  it("is given up with Esc, and an empty name keeps the old one", async () => {
    await show();
    expect(pressKey(typeProjectName("Neon City"), "Escape")).toEqual({ claimed: true, reachedBehind: false });
    await enter(typeProjectName("  "));
    expect(chosen()).toContain("Cyber Noir");
    expect(api.studioRemixUpdateProject).not.toHaveBeenCalled();
  });

  it("says why when it cannot be saved, and the old name is back", async () => {
    vi.mocked(api.studioRemixUpdateProject).mockRejectedValue(FAILURE);
    await show();
    await enter(typeProjectName("Neon City"));
    screen.getByText(FAILURE.message);
    expect(chosen()).toContain("Cyber Noir");
  });
});

const bibleButton = () => button("Visual bible");
const bible = () => textbox("Visual bible");

function writeBible(text: string) {
  fireEvent.click(bibleButton());
  fireEvent.change(bible(), { target: { value: text } });
}

async function choose(name: string) {
  fireEvent.pointerDown(screen.getByRole("combobox", { name: "Remix project" }), {
    button: 0,
    ctrlKey: false,
    pointerType: "mouse",
  });
  await press(screen.getByRole("option", { name: new RegExp(`^${name}`) }));
}

const question = () => screen.getByRole("alertdialog", { name: "Save the changes to the visual bible?" });
const answer = (name: string) => press(within(question()).getByRole("button", { name }));
const asked = () => screen.queryByRole("alertdialog") !== null;
const deleteQuestion = () => screen.getByRole("alertdialog", { name: 'Delete project "Cyber Noir"?' });
const activeId = () => useRemix.getState().activeProjectId;

describe("a visual bible with changes that are not saved", () => {
  it("is asked about before another project, and Stay keeps everything", async () => {
    await show();
    writeBible("rain, neon and fog");
    await choose("Desert");
    within(question()).getByText("The visual bible of “Cyber Noir” has changes that are not saved.");
    await answer("Stay");
    expect(asked()).toBe(false);
    expect(activeId()).toBe("p1");
    expect(bible().value).toBe("rain, neon and fog");
    expect(api.studioRemixUpdateProject).not.toHaveBeenCalled();
  });

  // A browser gives Enter on to what has the focus by then: the question's first button.
  it("claims the Enter that chooses the project, so it does not also answer the question", async () => {
    await show();
    writeBible("rain, neon and fog");
    fireEvent.keyDown(screen.getByRole("combobox", { name: "Remix project" }), { key: "Enter" });
    const option = screen.getByRole("option", { name: /^Desert/ });
    const event = createEvent.keyDown(option, { key: "Enter" });
    await act(async () => {
      fireEvent(option, event);
    });
    expect(event.defaultPrevented).toBe(true);
    question();
  });

  it("can be discarded, and the next project is shown", async () => {
    await show();
    writeBible("rain, neon and fog");
    await choose("Desert");
    await answer("Discard changes");
    expect(activeId()).toBe("p2");
    expect(api.studioRemixUpdateProject).not.toHaveBeenCalled();
    await choose("Cyber Noir");
    expect(asked()).toBe(false);
    expect(bible().value).toBe("rain and neon");
  });

  it("can be saved first; pressed twice it saves once, and nothing else can be pressed meanwhile", async () => {
    let done!: (p: RemixProject) => void;
    vi.mocked(api.studioRemixUpdateProject).mockImplementation(() => new Promise((r) => (done = r)));
    await show();
    writeBible("rain, neon and fog");
    await choose("Desert");
    await answer("Save");
    await answer("Save");
    expect(api.studioRemixUpdateProject).toHaveBeenCalledTimes(1);
    expect(api.studioRemixUpdateProject).toHaveBeenCalledWith("p1", { visualBible: "rain, neon and fog" });
    for (const name of ["Stay", "Discard changes", "Save"]) {
      expect(within(question()).getByRole<HTMLButtonElement>("button", { name }).disabled).toBe(true);
    }
    expect(activeId()).toBe("p1");
    await act(async () => done(updated("p1", { visualBible: "rain, neon and fog" })));
    expect(asked()).toBe(false);
    expect(activeId()).toBe("p2");
    screen.getByText("Visual bible saved.");
  });

  it("stays when the save fails, and says why", async () => {
    vi.mocked(api.studioRemixUpdateProject).mockRejectedValue(FAILURE);
    await show();
    writeBible("rain, neon and fog");
    await choose("Desert");
    await answer("Save");
    expect(asked()).toBe(false);
    expect(activeId()).toBe("p1");
    expect(bible().value).toBe("rain, neon and fog");
    screen.getByText(FAILURE.message);
  });

  it("is asked about before a new project is made", async () => {
    await show();
    writeBible("rain, neon and fog");
    fireEvent.click(button("New project"));
    fireEvent.change(textbox("New project"), { target: { value: "Sea" } });
    await press(button("Create"));
    expect(api.studioRemixCreateProject).not.toHaveBeenCalled();
    await answer("Stay");
    expect(textbox("New project").value).toBe("Sea");
    await press(button("Create"));
    await answer("Discard changes");
    expect(api.studioRemixCreateProject).toHaveBeenCalledWith("Sea", "", "16:9");
    expect(activeId()).toBe("p3");
    expect(useRemix.getState().bibleDrafts.p1).toBeUndefined();
  });

  it("is kept when the new project cannot be made", async () => {
    vi.mocked(api.studioRemixCreateProject).mockRejectedValue(FAILURE);
    await show();
    writeBible("rain, neon and fog");
    fireEvent.click(button("New project"));
    fireEvent.change(textbox("New project"), { target: { value: "Sea" } });
    await press(button("Create"));
    await answer("Discard changes");
    screen.getByText(FAILURE.message);
    expect(activeId()).toBe("p1");
    expect(bible().value).toBe("rain, neon and fog");
  });

  // The bible question's answers must never be followed by the delete question: its "Delete
  // project" button would take the second press of a double-click on Save or Discard.
  it("is asked about once before the project is deleted, in the delete question itself", async () => {
    await show();
    writeBible("rain, neon and fog");
    await press(button("Delete project"));
    expect(screen.queryByRole("alertdialog", { name: "Save the changes to the visual bible?" })).toBeNull();
    const sure = deleteQuestion();
    within(sure).getByText("The unsaved changes to its visual bible are deleted with it.");
    expect(within(sure).queryByRole("button", { name: /^(Save|Discard changes)$/ })).toBeNull();
    expect(sure.contains(document.activeElement)).toBe(true);
    expect(api.studioRemixDeleteProject).not.toHaveBeenCalled();
  });

  it("is kept if the project is not deleted, and goes with it when it is", async () => {
    await show();
    writeBible("rain, neon and fog");
    await press(button("Delete project"));
    await press(within(deleteQuestion()).getByRole("button", { name: "Cancel" }));
    expect(api.studioRemixDeleteProject).not.toHaveBeenCalled();
    expect(bible().value).toBe("rain, neon and fog");

    vi.mocked(api.studioRemixDeleteProject).mockRejectedValueOnce(FAILURE);
    await press(button("Delete project"));
    await press(within(deleteQuestion()).getByRole("button", { name: "Delete project" }));
    screen.getByText(FAILURE.message);
    expect(bible().value).toBe("rain, neon and fog");

    await press(button("Delete project"));
    await press(within(deleteQuestion()).getByRole("button", { name: "Delete project" }));
    expect(api.studioRemixDeleteProject).toHaveBeenLastCalledWith("p1");
    expect(activeId()).toBe("p2");
    expect(useRemix.getState().bibleDrafts).toEqual({});
  });

  it("says nothing of the visual bible in the delete question when nothing is unsaved", async () => {
    await show();
    await press(button("Delete project"));
    expect(within(deleteQuestion()).queryByText(/unsaved changes/)).toBeNull();
  });

  it.each(["Cancel", "Escape"])("gives the focus back to the delete button after %s", async (how) => {
    await show();
    writeBible("rain, neon and fog");
    await press(button("Delete project"));
    if (how === "Cancel") await press(within(deleteQuestion()).getByRole("button", { name: "Cancel" }));
    else {
      await act(async () => {
        fireEvent.keyDown(document.activeElement!, { key: "Escape" });
      });
    }
    expect(screen.queryByRole("alertdialog")).toBeNull();
    await waitFor(() => expect(document.activeElement).toBe(button("Delete project")));
    expect(bible().value).toBe("rain, neon and fog");
  });

  it("is asked about before the panel closes", async () => {
    await show();
    writeBible("rain, neon and fog");
    await press(bibleButton());
    await answer("Stay");
    expect(bible().value).toBe("rain, neon and fog");
    await press(bibleButton());
    await answer("Discard changes");
    expect(screen.queryByRole("textbox", { name: "Visual bible" })).toBeNull();
    fireEvent.click(bibleButton());
    expect(bible().value).toBe("rain and neon");
  });

  it("is saved from the question the panel's button asks", async () => {
    await show();
    writeBible("rain, neon and fog");
    await press(bibleButton());
    await answer("Save");
    expect(api.studioRemixUpdateProject).toHaveBeenCalledWith("p1", { visualBible: "rain, neon and fog" });
    expect(screen.queryByRole("textbox", { name: "Visual bible" })).toBeNull();
  });

  it("is not asked about when nothing changed", async () => {
    await show();
    writeBible("rain and neon  ");
    await choose("Desert");
    expect(asked()).toBe(false);
    expect(activeId()).toBe("p2");
  });

  it("is kept while Remix is left, and shown on coming back", async () => {
    const view = await show();
    writeBible("rain, neon and fog");
    view.unmount();
    await show();
    expect(bible().value).toBe("rain, neon and fog");
  });

  it("is saved by the panel's own button", async () => {
    await show();
    writeBible("rain, neon and fog");
    await press(button("Save"));
    expect(api.studioRemixUpdateProject).toHaveBeenCalledWith("p1", { visualBible: "rain, neon and fog" });
    screen.getByText("Visual bible saved.");
    await choose("Desert");
    expect(asked()).toBe(false);
  });

  it("claims its Esc, which reaches nothing behind it", async () => {
    await show();
    writeBible("rain, neon and fog");
    expect(pressKey(bible(), "Escape")).toEqual({ claimed: true, reachedBehind: false });
    expect(bible().value).toBe("rain, neon and fog");
  });
});
