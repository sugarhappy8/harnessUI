// Shared primitive types used across multiple frontend domains.

export interface ErrorInfo {
  code: string;
  message: string;
  nextStep: string;
  details: string;
}


export type { HardwareLine } from "../../components/studio/types";

export type ThinkingLimit = "noLimit" | "short" | "medium" | "long";
