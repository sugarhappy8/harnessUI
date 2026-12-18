// [0.6.7] Structured reverse-engineering prompt workflows surfaced in "/" and "+"
// whenever the Reverse engineering (rea) tool group is enabled for the active chat.

export interface ReverseWorkflow {
  id: string;
  label: string;
  hint: string;
  keywords: string[];
  prompt: string;
}

export const REVERSE_WORKFLOWS: readonly ReverseWorkflow[] = [
  {
    id: "triage",
    label: "Triage a binary",
    hint: "Fast file checks first, then open_binary + binary_overview",
    keywords: ["rea", "reverse", "binary", "triage", "overview", "exe", "elf", "dylib"],
    prompt:
      "Triage this binary using rea: start with fast file checks (hardening, imports/exports, certificates, or language/framework checks), then call open_binary and binary_overview. Summarize format, compiler/language, protections, key imports/exports, notable strings, and likely purpose with exact addresses and symbol names. ",
  },
  {
    id: "trace-feature",
    label: "Trace a feature in a binary",
    hint: "Use trace_feature, search_strings, xrefs, and analyze_function",
    keywords: ["rea", "reverse", "trace", "feature", "xrefs", "strings", "function", "decompile"],
    prompt:
      "Trace how this feature works in the binary using rea: use trace_feature, search_strings, and search_procedures to locate entry points, follow xrefs/callers/callees, and inspect the key functions with analyze_function or batch_decompile. Explain the control flow step by step, separating observed code facts (with exact addresses) from hypotheses. Feature to trace: ",
  },
  {
    id: "security-audit",
    label: "Security & hardening audit",
    hint: "Check protections, signatures, risky APIs, and suspicious strings",
    keywords: ["rea", "reverse", "security", "hardening", "audit", "aslr", "imports", "malware"],
    prompt:
      "Perform a static security and hardening audit of this binary using rea: run inspect_binary_hardening, inspect_pe_certificates (if PE), inspect_pe_imports/inspect_native_exports, and search_strings/trace_feature for network, crypto, process, or credential handling. Decompile suspicious functions with analyze_function or batch_decompile and report findings with exact addresses and evidence. ",
  },
  {
    id: "desktop-app",
    label: "Inspect a desktop or Electron app",
    hint: "Run inspect_desktop_application, Electron fuses, and JS map",
    keywords: ["rea", "reverse", "electron", "asar", "desktop", "app", "javascript", "fuses"],
    prompt:
      "Inspect this desktop application folder or archive using rea without running it: start with inspect_desktop_application, then run inspect_electron_fuses and analyze_javascript_application (for Electron/JS) or inspect_managed_artifact (for .NET) as appropriate. Summarize the stack, security switches, entry points, and notable modules. ",
  },
];
