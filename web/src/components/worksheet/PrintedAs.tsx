/**
 * The sheet numbers questions through the whole worksheet, but steps and instructions name them by
 * their number in the block (「item 2」). The print shows the sheet's number; the editor keeps the
 * stored text and says what will print.
 */
export function PrintedAs({ text }: { text: string | null }) {
  if (!text) return null;
  return (
    <p className="ws-printed-as quiet-note" lang="zh-Hant">
      印出時：<span lang="en">{text}</span>
    </p>
  );
}
