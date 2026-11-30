/**
 * Asks a yes or no question in a box and waits for the answer: true only for OK.
 *
 * In the app, tauri-plugin-dialog replaces `window.confirm` with an async function. It returns
 * a Promise of the answer, and a Promise is truthy whatever the answer is, so
 * `if (window.confirm(...))` never waits and always goes on. A browser returns the answer
 * itself. Awaiting covers both. A box that could not be shown counts as Cancel.
 *
 * This is the only file allowed to call `window.confirm` (eslint.config.js).
 */
export async function confirmBox(question: string): Promise<boolean> {
  try {
    const answer: boolean | Promise<boolean> = window.confirm(question);
    return (await answer) === true;
  } catch {
    return false;
  }
}
