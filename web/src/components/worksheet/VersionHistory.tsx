import { clock, dateTime } from "../../lib/time";
import { InlineConfirm } from "../InlineConfirm";
import { SheetViewPicker } from "./SheetViewPicker";
import { useCallback, useEffect, useId, useMemo, useRef, useState } from "react";
import { api, errorMessage } from "../../api/client";
import type { WsAudience, WsLevel, WsSheet, WsSheetBlock, WsVersionRestored, WsVersionRow } from "../../api/types";
import { Dialog } from "../Dialog";
import { ErrorText } from "../common";
import { SheetPreview } from "../prep/SheetPreview";

/**
 * 版本紀錄 (docs/API.md「版本紀錄與還原整份學習單」): every version of the whole worksheet, newest
 * first, each readable as a sheet; 「還原成這一版」 writes that version's content as a NEW version, so
 * nothing is lost (the versions after it stay in the list and can be switched back to).
 */


/** What produced a version, in one short phrase (`oldest`: the first version of the worksheet). */
export function versionLabel(
  row: Pick<WsVersionRow, "cause" | "source" | "version_no" | "empty">,
  oldest: boolean,
): string {
  const src = row.source ?? null;
  const cause = typeof src?.cause === "string" ? src.cause : row.cause;
  switch (cause) {
    case "created":
      return row.empty ? "建立（還沒有內容）" : "建立";
    case "generate":
      return oldest ? "Manna 產生" : "整份重新產生";
    case "regenerate":
      return "重新產生一區";
    case "block_proposal":
    case "block_proposal_pictures":
      return "Manna 修改一區";
    case "prep_turn":
    case "revise":
      return "對話修改";
    case "edit":
      return "手動編輯";
    case "undo":
      return "復原";
    case "vocabulary":
      return "字詞";
    case "pictures":
      return "圖片";
    case "restore":
      return src?.adopted_kind === "worksheet" && typeof src.adopted_version_no === "number"
        ? `還原成第 ${src.adopted_version_no} 版`
        : "採用一區的過往版本";
    default:
      return oldest ? "Manna 產生" : "修改";
  }
}

/** One line of the list: a version, or several consecutive small automatic changes folded together. */
type Entry = { kind: "row"; row: WsVersionRow } | { kind: "group"; key: number; rows: WsVersionRow[] };

/** Causes that fold into a run when they are small automatic changes (no snapshot). */
export const FOLDED_CAUSES = ["edit", "vocabulary", "pictures"] as const;

/**
 * Consecutive small automatic changes (`cause` in FOLDED_CAUSES, no snapshot) become one group, so
 * autosave does not bury the versions that matter. The newest version always stays a row of its own
 * (it says 目前), and a lone change stays a row. `rows` are newest first.
 */
export function groupVersions(rows: WsVersionRow[]): Entry[] {
  const plain = (r: WsVersionRow, i: number) =>
    i > 0 && !r.snapshot && (FOLDED_CAUSES as readonly string[]).includes(r.cause);
  const out: Entry[] = [];
  let run: WsVersionRow[] = [];
  const flushRun = () => {
    if (run.length === 1) out.push({ kind: "row", row: run[0]! });
    else if (run.length > 1) out.push({ kind: "group", key: run[0]!.version_no, rows: run });
    run = [];
  };
  rows.forEach((r, i) => {
    if (plain(r, i)) run.push(r);
    else {
      flushRun();
      out.push({ kind: "row", row: r });
    }
  });
  flushRun();
  return out;
}

/**
 * What a version changed against the current one, block by block (#597): 「和目前的第 5 版比：
 * C 區改了第 1、3 題；B 區的說明或步驟不同；目前版本沒有 D 區；目前版本多了「Wrap-up」。」
 * null when they are the same.
 */
export function sheetChanges(older: WsSheet, current: WsSheet, currentNo: number): string | null {
  const nameOf = (b: WsSheetBlock) => (b.label ? `${b.label} 區` : `「${b.title}」`);
  // 「目前版本沒有 D 區」, but 「目前版本多了「Wrap-up」」: no space before a bracket.
  const after = (lead: string, b: WsSheetBlock) => (b.label ? `${lead} ${nameOf(b)}` : `${lead}${nameOf(b)}`);
  const parts: string[] = [];
  const olderIds = new Set(older.blocks.map((b) => b.id));

  for (const b of older.blocks) {
    const name = nameOf(b);
    const match = current.blocks.find((c) => c.id === b.id);
    if (!match) {
      parts.push(after("目前版本沒有", b));
      continue;
    }
    const olderById = new Map(b.items.map((it, i) => [it.id, { it, i }]));
    const matchById = new Map(match.items.map((it, i) => [it.id, { it, i }]));
    const changed: number[] = [];
    for (const [id, { it, i }] of olderById) {
      const other = matchById.get(id);
      if (!other || JSON.stringify(it) !== JSON.stringify(other.it)) changed.push(i + 1);
    }
    for (const [id, { i }] of matchById) {
      if (!olderById.has(id)) changed.push(i + 1);
    }
    if (changed.length > 0) {
      const unique = [...new Set(changed)].sort((a, b) => a - b);
      parts.push(`${name}改了第 ${unique.join("、")} 題`);
    } else {
      const { items: _oi, ...olderRest } = b;
      const { items: _mi, ...matchRest } = match;
      if (JSON.stringify(olderRest) !== JSON.stringify(matchRest)) parts.push(`${name}的說明或步驟不同`);
    }
  }
  for (const b of current.blocks) {
    if (!olderIds.has(b.id)) parts.push(after("目前版本多了", b));
  }

  if (parts.length === 0) return null;
  return `和目前的第 ${currentNo} 版比：${parts.join("；")}。`;
}

export function VersionHistoryDialog({
  worksheetId,
  beforeOpen,
  levels = [],
  studentOrder = [],
  initialVersionNo,
  returnFocus,
  onClose,
  onRestored,
}: {
  worksheetId: number;
  beforeOpen?: () => Promise<string | null>;
  /** Where focus goes when the dialog closes (the menu item that opened it is gone by then). */
  returnFocus?: () => HTMLElement | null;
  levels?: WsLevel[];
  /** The worksheet's `student_order`, for the code each version tab shows. */
  studentOrder?: readonly WsLevel[];
  /** Open with this version selected (a chat card's 「產生了第 N 版」); ignored when it does not exist. */
  initialVersionNo?: number;
  onClose: () => void;
  onRestored: (done: WsVersionRestored) => void;
}) {
  const ids = useId();
  const [rows, setRows] = useState<WsVersionRow[] | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [picked, setPicked] = useState<number | null>(null);
  const [audience, setAudience] = useState<WsAudience>("student");
  const [level, setLevel] = useState<WsLevel | undefined>(undefined);
  const [sheet, setSheet] = useState<{ no: number; sheet: WsSheet } | null>(null);
  const [current, setCurrent] = useState<{ no: number; level?: WsLevel; audience: WsAudience; sheet: WsSheet } | null>(null);
  const [sheetError, setSheetError] = useState<string | null>(null);
  const [asking, setAsking] = useState(false);
  const [busy, setBusy] = useState(false);
  const [onlySnapshots, setOnlySnapshots] = useState(false);
  const [open, setOpen] = useState<ReadonlySet<number>>(new Set());
  const [renaming, setRenaming] = useState<string | null>(null);
  const [removing, setRemoving] = useState(false);
  const safe = useRef<HTMLButtonElement>(null);
  const previewRef = useRef<HTMLElement>(null);
  const renameInput = useRef<HTMLInputElement>(null);
  const initialRef = useRef(initialVersionNo);
  const beforeRef = useRef(beforeOpen);
  useEffect(() => {
    beforeRef.current = beforeOpen;
  });

  useEffect(() => {
    let alive = true;
    (async () => {
      const failed = (await beforeRef.current?.()) ?? null;
      if (failed) throw new Error(`沒有儲存成功，所以還看不到最新的版本紀錄：${failed}`);
      const list = await api.worksheetVersions(worksheetId);
      if (!alive) return;
      setRows(list);
      const want = initialRef.current;
      const start = want !== undefined && list.some((r) => r.version_no === want) ? want : (list[0]?.version_no ?? null);
      setPicked(start);
      // The folded group the picked version is in starts open.
      const holder = groupVersions(list).find((e) => e.kind === "group" && e.rows.some((r) => r.version_no === start));
      if (holder?.kind === "group") setOpen(new Set([holder.key]));
    })().catch((err: unknown) => {
      if (alive) setError(errorMessage(err));
    });
    return () => {
      alive = false;
    };
  }, [worksheetId]);

  useEffect(() => {
    if (picked === null) return undefined;
    let alive = true;
    api
      .worksheetVersionSheet(worksheetId, picked, audience, level)
      .then((s) => {
        if (!alive) return;
        setSheet({ no: picked, sheet: s });
        setSheetError(null);
      })
      .catch((err: unknown) => {
        if (alive) {
          setSheet(null);
          setSheetError(errorMessage(err));
        }
      });
    return () => {
      alive = false;
    };
  }, [worksheetId, picked, audience, level]);

  // The current version's sheet, used to say what the picked version changed (#597).
  useEffect(() => {
    const latestNo = rows?.[0]?.version_no ?? null;
    if (latestNo === null || picked === latestNo) return undefined;
    let alive = true;
    api
      .worksheetVersionSheet(worksheetId, latestNo, audience, level)
      .then((s) => {
        if (!alive) return;
        setCurrent({ no: latestNo, level, audience, sheet: s });
      })
      .catch(() => {
        // Ignore: the diff line is simply not shown.
      });
    return () => {
      alive = false;
    };
  }, [worksheetId, rows, picked, audience, level]);

  useEffect(() => {
    if (asking) safe.current?.focus();
  }, [asking]);
  const renamingNow = renaming !== null;
  useEffect(() => {
    if (renamingNow) renameInput.current?.focus();
  }, [renamingNow]);

  // Stable: the preview reads the pictures of the version through it.
  const loadImage = useCallback((imageId: number) => api.worksheetImage(worksheetId, imageId), [worksheetId]);

  const latest = rows?.[0]?.version_no ?? null;
  // The oldest version that has blocks is Manna's first generation: the versions before it are empty
  // (learning objectives only, or every block deleted again), so they are never the first generation.
  const firstFilled = rows ? [...rows].reverse().find((r) => !r.empty)?.version_no : undefined;
  const row = rows?.find((r) => r.version_no === picked) ?? null;
  const isLatest = picked !== null && picked === latest;
  const entries = useMemo<Entry[]>(
    () =>
      !rows
        ? []
        : onlySnapshots
          ? rows.filter((r) => r.snapshot && !(r.cause === "created" && r.empty)).map((r) => ({ kind: "row", row: r }))
          : groupVersions(rows.filter((r) => !(r.cause === "created" && r.empty))),
    [rows, onlySnapshots],
  );

  function changeSnapshot(versionNo: number, snapshot: WsVersionRow["snapshot"]) {
    setRows((prev) => prev?.map((r) => (r.version_no === versionNo ? { ...r, snapshot } : r)) ?? prev);
  }

  async function renameSnapshot() {
    const snap = row?.snapshot;
    if (!snap || renaming === null) return;
    setBusy(true);
    setError(null);
    try {
      const done = await api.renameWorksheetSnapshot(worksheetId, snap.id, renaming);
      changeSnapshot(done.version_no, { id: done.id, name: done.name });
      setRenaming(null);
    } catch (err) {
      setError(errorMessage(err));
    } finally {
      setBusy(false);
    }
  }

  async function removeSnapshot() {
    const snap = row?.snapshot;
    if (!snap || !row) return;
    setBusy(true);
    setError(null);
    try {
      await api.removeWorksheetSnapshot(worksheetId, snap.id);
      changeSnapshot(row.version_no, null);
      setRemoving(false);
    } catch (err) {
      setError(errorMessage(err));
      setRemoving(false);
    } finally {
      setBusy(false);
    }
  }

  function pick(no: number) {
    setPicked(no);
    setAsking(false);
    setRenaming(null);
    setRemoving(false);
  }

  function renderRow(r: WsVersionRow) {
    return (
      <li key={r.version_no}>
        <button
          type="button"
          className={`ws-history-step${r.version_no === picked ? " is-selected" : ""}`}
          aria-current={r.version_no === picked ? "true" : undefined}
          onClick={() => pick(r.version_no)}
        >
          <span className="ws-history-label">
            {r.version_no === 0 ? "" : `第 ${r.version_no} 版：`}
            {versionLabel(r, r.version_no === firstFilled)}
          </span>
          {r.snapshot && (
            <span className="ws-history-snap">
              <span className="sr-only">名稱：</span>
              {r.snapshot.name}
            </span>
          )}
          <span className="ws-history-time">{dateTime(r.created_at)}</span>
          {r.version_no === latest && <span className="ws-history-now">目前</span>}
        </button>
      </li>
    );
  }

  async function restore() {
    if (picked === null || latest === null) return;
    setBusy(true);
    setError(null);
    try {
      onRestored(await api.restoreWorksheetVersion(worksheetId, picked, latest));
    } catch (err) {
      setError(errorMessage(err));
      setAsking(false);
    } finally {
      setBusy(false);
    }
  }

  return (
    <Dialog
      title="版本紀錄"
      size="large"
      className="ws-history-dialog"
      returnFocus={returnFocus}
      onClose={onClose}
      busy={busy}
    >
      <div className="ws-history" lang="zh-Hant">
        {!rows && !error && <p className="quiet-note">載入中…</p>}
        <ErrorText message={error} />
        {rows && row && (
          <>
            <p className="quiet-note">
              整份學習單每一次的樣子都留著，新的在前。選一版看內容，按「還原成這一版」會把學習單換成那個樣子，並存成新的一版；現在這一版和其他版本都還在，隨時可以換回來。
            </p>
            <div className="ws-history-body">
              <div className="ws-history-side">
                <label className="ws-history-filter">
                  <input type="checkbox" checked={onlySnapshots} onChange={(e) => setOnlySnapshots(e.target.checked)} />
                  <span>只看有名字的版本</span>
                </label>
                {onlySnapshots && entries.length === 0 && (
                  <p className="quiet-note">還沒有命名的版本。在工具列的「第 {latest} 版」選單按「為這一版命名…」，就能幫重要的版本取名字。</p>
                )}
                <ol className="ws-history-list" aria-label="學習單的版本">
                  {entries.map((e) => {
                    if (e.kind === "row") return renderRow(e.row);
                    const expanded = open.has(e.key);
                    const first = e.rows[e.rows.length - 1]!;
                    return (
                      <li key={`g${e.key}`}>
                        <button
                          type="button"
                          className="ws-history-group"
                          aria-expanded={expanded}
                          onClick={() =>
                            setOpen((prev) => {
                              const next = new Set(prev);
                              if (!next.delete(e.key)) next.add(e.key);
                              return next;
                            })
                          }
                        >
                          {e.rows.every((r) => r.cause === "edit")
                            ? `手動編輯 ×${e.rows.length}，${clock(first.created_at)} 到 ${clock(e.rows[0]!.created_at)}`
                            : `小修改 ×${e.rows.length}（手動編輯、字詞、圖片），${clock(first.created_at)} 到 ${clock(e.rows[0]!.created_at)}`}
                        </button>
                        {expanded && <ol className="ws-history-sublist">{e.rows.map(renderRow)}</ol>}
                      </li>
                    );
                  })}
                </ol>
              </div>
              <section className="ws-history-preview" ref={previewRef} tabIndex={-1} aria-label={row.version_no === 0 ? "建立時的內容" : `第 ${row.version_no} 版的內容`}>
                {row.snapshot && (
                  <div className="ws-history-snapshot">
                    {renaming !== null ? (
                      <form
                        className="button-row"
                        onSubmit={(e) => {
                          e.preventDefault();
                          if (!busy) void renameSnapshot();
                        }}
                      >
                        <label className="sr-only" htmlFor={`${ids}-snap`}>
                          版本名稱
                        </label>
                        <input
                          id={`${ids}-snap`}
                          type="text"
                          value={renaming}
                          maxLength={60}
                          ref={renameInput}
                          onChange={(e) => setRenaming(e.target.value)}
                        />
                        <button type="submit" className="secondary-button" disabled={busy}>
                          儲存名稱
                        </button>
                        <button type="button" className="text-link is-plain" disabled={busy} onClick={() => setRenaming(null)}>
                          取消
                        </button>
                      </form>
                    ) : (
                      <div className={removing ? undefined : "button-row"}>
                        {!removing && (
                          <>
                            <strong>名稱：{row.snapshot.name}</strong>
                            <button type="button" className="text-link is-plain" onClick={() => setRenaming(row.snapshot!.name)}>
                              改名
                            </button>
                          </>
                        )}
                        <InlineConfirm
                          as="div"
                          className="button-row"
                          triggerLabel="移除名稱"
                          groupLabel="確認移除名稱"
                          question={<span>只拿掉「{row.snapshot.name}」這個名稱，這一版仍留在版本紀錄裡。</span>}
                          confirmLabel="確定移除"
                          cancelLabel="不移除"
                          open={removing}
                          onOpenChange={setRemoving}
                          disabled={busy}
                          disableCancel={busy}
                          onConfirm={removeSnapshot}
                          focusAfterConfirm={() => previewRef.current}
                        />
                      </div>
                    )}
                  </div>
                )}
                {!isLatest &&
                  latest !== null &&
                  sheet?.no === picked &&
                  current?.no === latest &&
                  current.audience === audience &&
                  current.level === level && (
                    <p className="ws-history-diff">
                      {sheetChanges(sheet.sheet, current.sheet, latest) ?? `和目前的第 ${latest} 版內容一樣。`}
                    </p>
                  )}
                <div className="ws-tool-row">
                  <SheetViewPicker
                    audience={{ current: audience, onChange: setAudience }}
                    levels={levels}
                    level={level ?? sheet?.sheet.level}
                    onLevel={setLevel}
                    panelId={`${ids}-sheet`}
                    studentOrder={studentOrder}
                  />
                </div>
                <div
                  id={`${ids}-sheet`}
                  role={levels.length > 1 ? "tabpanel" : undefined}
                  aria-labelledby={levels.length > 1 && (level ?? sheet?.sheet.level) ? `${ids}-sheet-tab-${level ?? sheet?.sheet.level}` : undefined}
                >
                  <ErrorText message={sheetError} />
                  {!sheet && !sheetError && <p className="quiet-note">載入這一版…</p>}
                  {sheet && sheet.no === picked && (
                    <SheetPreview
                      sheet={sheet.sheet}
                      pictures={{ worksheetId, load: loadImage }}
                    />
                  )}
                </div>
                {asking ? (
                  <div className="ws-history-ask" role="alert">
                    <p>
                      要把整份學習單換成第 {row.version_no} 版的樣子嗎？會存成新的第 {(latest ?? 0) + 1} 版，現在這一版仍留在版本紀錄裡。
                    </p>
                    <div className="button-row">
                      <button ref={safe} type="button" className="secondary-button" disabled={busy} onClick={() => setAsking(false)}>
                        不要還原
                      </button>
                      <button type="button" className="text-link is-plain" disabled={busy} onClick={() => void restore()}>
                        還原
                      </button>
                    </div>
                  </div>
                ) : (
                  <div className="button-row ws-history-actions">
                    <button type="button" className="secondary-button" disabled={isLatest || row.empty || busy} onClick={() => setAsking(true)}>
                      還原成這一版
                    </button>
                    {isLatest && <span className="quiet-note">這就是現在的版本。</span>}
                    {!isLatest && row.empty && <span className="quiet-note">這一版沒有任何區塊，不能還原。</span>}
                  </div>
                )}
              </section>
            </div>
          </>
        )}
      </div>
    </Dialog>
  );
}
