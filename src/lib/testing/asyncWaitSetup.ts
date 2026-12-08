// A vitest setup file (vite.config.ts): findBy* and waitFor wait up to 4 s instead of
// testing-library's 1 s, still under vitest's 5 s test limit so a miss says what was missing.
// On a busy CI runner, with ~190 test files in parallel, a query by role and name over a whole
// page can take longer than 1 s, and a test failed there for no fault of the app (the Voice model
// sheet, December 2026). A wait still ends the moment its element appears.
import { configure } from "@testing-library/react";

configure({ asyncUtilTimeout: 4000 });
