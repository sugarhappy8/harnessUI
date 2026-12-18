// The two halves of Voice joined (0.3.0 Task X1). `contract.json`, beside this file, is the one
// fixture both halves are checked against: this test checks the webview's side of it (the types
// in types.ts, the wrappers in api.ts, commands.list, the error codes the webview tells apart
// and the words it has for each rule, and the limits it holds to), and
// src-tauri/src/voice/contract_tests.rs checks the Rust side (every DTO serialised, every
// command's arguments and answer, the events, the codes and the limits). A name changed on one
// side alone fails one of the two.
import { readdirSync, readFileSync, statSync } from "node:fs";
import { dirname, join, relative } from "node:path";
import { fileURLToPath } from "node:url";
import ts from "typescript";
import { describe, expect, it } from "vitest";
import * as words from "../../lib/words";
import * as speech from "../../lib/speech";
import * as store from "../../store/voice";
import contract from "./contract.json";

const HERE = dirname(fileURLToPath(import.meta.url));
const ROOT = join(HERE, "../../..");
const read = (path: string) => readFileSync(join(ROOT, path), "utf8");

/** A TypeScript file, parsed. */
function parse(path: string): ts.SourceFile {
  return ts.createSourceFile(path, read(path), ts.ScriptTarget.Latest, true);
}

/** A type as the contract writes it: its TypeScript text on one line. */
const typeText = (node: ts.Node, file: ts.SourceFile) => node.getText(file).replace(/\s+/g, " ").trim();

type Fields = Record<string, string>;

/** An object type's fields, `name?` for an optional one, each with its type's text. */
function fieldsOf(members: ts.NodeArray<ts.TypeElement>, file: ts.SourceFile): Fields {
  const out: Fields = {};
  for (const m of members) {
    if (!ts.isPropertySignature(m) || !m.type) throw new Error(`not a field: ${m.getText(file)}`);
    out[m.name.getText(file) + (m.questionToken ? "?" : "")] = typeText(m.type, file);
  }
  return out;
}

/** A type alias as the contract writes it: a union of strings (`enum`), a union of objects told
 *  apart by `kind` (`tag`, `variants`), a `Partial<Omit<…>>` (`partialOf`, `omit`), or another
 *  type with more fields (`extends`, `fields`). */
function aliasShape(type: ts.TypeNode, file: ts.SourceFile): unknown {
  if (ts.isUnionTypeNode(type) && type.types.every((t) => ts.isLiteralTypeNode(t) && ts.isStringLiteral(t.literal))) {
    return { enum: type.types.map((t) => ((t as ts.LiteralTypeNode).literal as ts.StringLiteral).text) };
  }
  if (ts.isUnionTypeNode(type) && type.types.every(ts.isTypeLiteralNode)) {
    const variants: Record<string, Fields> = {};
    for (const t of type.types as ts.NodeArray<ts.TypeLiteralNode>) {
      const { kind, ...rest } = fieldsOf(t.members, file);
      variants[JSON.parse(kind!) as string] = rest;
    }
    return { tag: "kind", variants };
  }
  if (ts.isTypeReferenceNode(type) && typeText(type.typeName, file) === "Partial") {
    const omit = type.typeArguments![0] as ts.TypeReferenceNode;
    return { partialOf: typeText(omit.typeArguments![0]!, file), omit: [JSON.parse(typeText(omit.typeArguments![1]!, file))] };
  }
  if (ts.isIntersectionTypeNode(type) && type.types.length === 2 && ts.isTypeLiteralNode(type.types[1]!)) {
    return { extends: typeText(type.types[0]!, file), fields: fieldsOf((type.types[1] as ts.TypeLiteralNode).members, file) };
  }
  throw new Error(`a type the contract has no shape for: ${type.getText(file)}`);
}

/** Every type a file declares or re-exports via `export *` (or only the one named `only`), as the contract writes them. */
function typesOf(path: string, only?: string): Record<string, unknown> {
  const file = parse(path);
  const out: Record<string, unknown> = {};
  for (const s of file.statements) {
    if (ts.isExportDeclaration(s) && !s.exportClause && s.moduleSpecifier && ts.isStringLiteral(s.moduleSpecifier)) {
      const spec = s.moduleSpecifier.text;
      if (spec.startsWith(".")) {
        const sub = join(dirname(path), spec.endsWith(".ts") ? spec : `${spec}.ts`);
        Object.assign(out, typesOf(sub, only));
      }
      continue;
    }
    if ((!ts.isInterfaceDeclaration(s) && !ts.isTypeAliasDeclaration(s)) || (only && s.name.text !== only)) continue;
    out[s.name.text] = ts.isInterfaceDeclaration(s) ? { fields: fieldsOf(s.members, file) } : aliasShape(s.type, file);
  }
  return out;
}

/** The answer's type of a wrapper as the contract writes it: a WAV file is `bytes`. */
const answer = (type: string) => (type === "ArrayBuffer" ? "bytes" : type);

interface Wrapper {
  command: string;
  args: Record<string, string>;
  returns: string;
}

/** Every `invoke` in api.ts: the command, its arguments with the wrapper's types for them, and
 *  the type of what it answers. */
function wrappers(): Wrapper[] {
  const file = parse("src/components/voice/api.ts");
  const out: Wrapper[] = [];
  const visit = (node: ts.Node, params: Record<string, string>) => {
    let here = params;
    if (ts.isArrowFunction(node) || ts.isFunctionDeclaration(node)) {
      here = { ...params };
      for (const p of node.parameters) if (p.type) here[p.name.getText(file)] = typeText(p.type, file);
    }
    if (ts.isCallExpression(node) && node.expression.getText(file) === "invoke") {
      const [name, args] = node.arguments;
      if (!name || !ts.isStringLiteral(name)) throw new Error(`invoke without a command's name: ${node.getText(file)}`);
      const sent: Record<string, string> = {};
      if (args) {
        if (!ts.isObjectLiteralExpression(args)) throw new Error(`arguments not written out: ${node.getText(file)}`);
        for (const p of args.properties) {
          if (!ts.isShorthandPropertyAssignment(p)) throw new Error(`an argument not passed as it is: ${p.getText(file)}`);
          sent[p.name.text] = here[p.name.text] ?? "?";
        }
      }
      const type = node.typeArguments?.[0];
      out.push({ command: name.text, args: sent, returns: type ? answer(typeText(type, file)) : "?" });
    }
    ts.forEachChild(node, (child) => visit(child, here));
  };
  visit(file, {});
  return out;
}

/** Every `listen` in api.ts: the event and the type of its payload (`null` for none). */
function listeners(): Record<string, string | null> {
  const file = parse("src/components/voice/api.ts");
  const out: Record<string, string | null> = {};
  const visit = (node: ts.Node) => {
    if (ts.isCallExpression(node) && node.expression.getText(file) === "listen") {
      const [name] = node.arguments;
      if (!name || !ts.isStringLiteral(name)) throw new Error(`listen without an event's name: ${node.getText(file)}`);
      const type = node.typeArguments?.[0];
      out[name.text] = type ? typeText(type, file) : null;
    }
    ts.forEachChild(node, visit);
  };
  visit(file);
  return out;
}

/** Every TypeScript file under `dir` (from the repository's root). */
function filesUnder(dir: string): string[] {
  const out: string[] = [];
  for (const name of readdirSync(join(ROOT, dir))) {
    const path = join(dir, name);
    if (statSync(join(ROOT, path)).isDirectory()) out.push(...filesUnder(path));
    else if (/\.tsx?$/.test(name)) out.push(path);
  }
  return out;
}

/** A test, or a helper only tests and the preview harness use. */
const forTests = (path: string) => /\.test\.tsx?$/.test(path) || /\/testing\//.test(path) || path.startsWith("e2e/");

const COMMANDS = Object.keys(contract.commands);
const CODES = Object.keys(contract.errorCodes);

/** Each `"voice_…"` written in `path` that is not a command's name: a code of the backend's. */
function codesIn(path: string): string[] {
  const source = read(path);
  return [...source.matchAll(/["'`](voice_[a-z_]+)["'`]/g)].map((m) => m[1]!).filter((c) => !COMMANDS.includes(c));
}

describe("the contract's types are types.ts's", () => {
  it("every type, field by field, as types.ts writes it", () => {
    expect(typesOf("src/components/voice/types.ts")).toEqual(contract.types);
  });

  it("the app's own types Voice's carry, as their files write them", () => {
    for (const [name, external] of Object.entries(contract.external)) {
      if (external.fields === null) continue;
      expect(typesOf(external.from, name)[name], name).toEqual({ fields: external.fields });
    }
  });

  it("every type a field names is the contract's, the app's, or a plain one", () => {
    const known = new Set([...Object.keys(contract.types), ...Object.keys(contract.external), "string", "number", "boolean", "null"]);
    const fieldTypes = Object.values(contract.types).flatMap((shape) => {
      const s = shape as { fields?: Fields; variants?: Record<string, Fields> };
      return [...Object.values(s.fields ?? {}), ...Object.values(s.variants ?? {}).flatMap((v) => Object.values(v))];
    });
    for (const type of fieldTypes) {
      for (const part of type.split(" | ")) {
        const bare = part.replace(/\[\]$/, "");
        if (/^"[^"]*"$/.test(bare)) continue;
        expect(known.has(bare), `${type}: ${bare}`).toBe(true);
      }
    }
  });
});

describe("every command the webview calls is the contract's, and listed", () => {
  it("each wrapper sends a command of the contract with its arguments, their types and its answer", () => {
    const sent = wrappers();
    for (const w of sent) {
      const command = (contract.commands as Record<string, { args: Record<string, string>; returns: string }>)[w.command];
      expect(command, `${w.command} is not in the contract`).toBeDefined();
      expect(w.args, w.command).toEqual(command!.args);
      expect(w.returns, w.command).toBe(command!.returns);
    }
    expect(sent.map((w) => w.command).sort()).toEqual([...COMMANDS].sort());
  });

  it("commands.list lists every command the webview calls, and every listed voice_ command has a wrapper", () => {
    const listed = read("src-tauri/commands.list")
      .split("\n")
      .map((l) => l.trim())
      .filter((l) => l.startsWith("voice_"));
    const called = wrappers().map((w) => w.command);
    for (const c of called) expect(listed, `${c} is not in commands.list`).toContain(c);
    for (const c of listed) expect(called, `${c} has no wrapper in api.ts`).toContain(c);
  });
});

describe("every event the backend sends is one the webview listens to, with its payload", () => {
  it("api.ts listens to exactly the contract's events", () => {
    expect(listeners()).toEqual(contract.events);
  });
});

describe("the error codes", () => {
  it("each rule the backend refuses with a code has the webview's own words, where the webview checks it first", () => {
    for (const [code, paths] of Object.entries(contract.errorCodes)) {
      for (const path of paths) {
        const found = path.split(".").reduce<unknown>((at, key) => (at as Record<string, unknown> | undefined)?.[key], words);
        expect(typeof found === "string" || typeof found === "function", `${code}: ${path}`).toBe(true);
      }
    }
  });

  it("the codes the webview's code tells apart are the contract's webviewTests", () => {
    const told = new Set(
      [...filesUnder("src")].filter((f) => !forTests(f)).flatMap((f) => codesIn(f)),
    );
    expect([...told].sort()).toEqual([...contract.webviewTests].sort());
    for (const code of contract.webviewTests) expect(CODES, code).toContain(code);
  });

  it("every voice_ code a webview file, test or preview mock names is one the backend can answer", () => {
    for (const file of [...filesUnder("src"), ...filesUnder("e2e/preview")]) {
      for (const code of codesIn(file)) expect(CODES, `${relative(ROOT, join(ROOT, file))}: ${code}`).toContain(code);
    }
  });
});

describe("the limits both halves hold to", () => {
  it("are the webview's", () => {
    expect({
      clipChars: store.CLIP_MAX_CHARS,
      speakChars: speech.MAX_SPEAK_CHARS,
      nameChars: store.NAME_MAX,
      referenceLeastSeconds: store.REFERENCE_LEAST_SECONDS,
      referenceMostSeconds: store.REFERENCE_MOST_SECONDS,
      referenceParts: store.REFERENCE_MOST_PARTS,
      searchChars: store.SEARCH_MAX_CHARS,
    }).toEqual(contract.limits);
  });
});
