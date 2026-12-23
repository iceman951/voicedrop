const isMac = navigator.userAgent.includes("Mac");

const KEY_LABELS: Record<string, string> = {
  CommandOrControl: isMac ? "⌘" : "Ctrl",
  Super: isMac ? "⌘" : "Win",
  Alt: isMac ? "⌥" : "Alt",
  ArrowUp: "↑",
  ArrowDown: "↓",
  ArrowLeft: "←",
  ArrowRight: "→",
};

/** Splits a stored shortcut such as `CommandOrControl+Shift+Space` into the key names to show. */
export function shortcutKeys(shortcut: string): string[] {
  return shortcut
    .split("+")
    .map((key) => key.trim())
    .filter(Boolean)
    .map((key) => KEY_LABELS[key] ?? key);
}

/** Keys that nobody types with, so they can be a global shortcut without a modifier. */
const STANDALONE_KEY = /^(F\d{1,2}|Pause|ScrollLock|Insert)$/;

/** The shortcut for a key press, or null while only modifiers are held or the key needs one. */
export function shortcutFromEvent(e: KeyboardEvent): string | null {
  if (["Control", "Shift", "Alt", "Meta"].includes(e.key)) return null;

  const parts: string[] = [];
  if (e.ctrlKey) parts.push("Ctrl");
  if (e.metaKey) parts.push("Super");
  if (e.altKey) parts.push("Alt");
  if (e.shiftKey) parts.push("Shift");
  if (parts.length === 0 && !STANDALONE_KEY.test(e.code)) return null;

  parts.push(e.code.replace(/^(Key|Digit)/, ""));
  return parts.join("+");
}
