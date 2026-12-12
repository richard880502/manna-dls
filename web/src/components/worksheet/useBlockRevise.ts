import { usePoll } from "../../lib/usePoll";
import { useCallback, useEffect, useRef, useState } from "react";
import { api, errorMessage } from "../../api/client";
import type {
  CreateWorksheetCommentRequest,
  ReviseWorksheetBlockRequest,
  UpdateWorksheetCommentRequest,
  PictureOutcome,
  WorksheetComment,
  WsProposal,
  WsProposalAccepted,
  WorksheetState,
} from "../../api/types";
import {
  blockOfNote,
  blockReviseConfig,
} from "../../lib/blockRevise";
import { habitWordsSent } from "../../lib/memory";

export interface BlockReviseOptions {
  /** Runs before a revision is asked for or accepted (the editor saves first); a message stops it. */
  beforeAction?: () => Promise<string | null>;
  /** 採用 wrote a new version: the worksheet as it is now. */
  onApplied?: (accepted: WsProposalAccepted) => void;
  /** Changes when someone else started a revision (the prep page's bottom bar): load again. */
  reloadKey?: unknown;
  /** The worksheet's current version: 「已採用」 stays only while nothing else changed it. */
  versionNo?: number | null;
  /** 復原 (right after 採用) wrote a new version: the worksheet as it is now. */
  onUndone?: (state: WorksheetState) => void;
}

export interface BlockRevise {
  comments: WorksheetComment[];
  proposals: WsProposal[];
  /** Notes or proposals could not be loaded (an older server, a network hiccup). */
  loadFailed: boolean;
  /** The last action that failed, and the block it was about. */
  error: { blockId: string | null; message: string } | null;
  /** An action is being sent. */
  busy: boolean;
  /** A revision runs somewhere in the worksheet (only one at a time). */
  running: boolean;
  notesOf: (blockId: string) => WorksheetComment[];
  proposalOf: (blockId: string) => WsProposal | undefined;
  /** What 採用 did with the picture actions of a block (until the next action on it). */
  picturesOf: (blockId: string) => PictureOutcome[];
  /** 「已採用」: true right after 採用, until the block is changed again by anything. */
  justAccepted: (blockId: string) => boolean;
  /** 復原 of the 採用 just made (the block's text and pictures go back as they were). */
  undoAccepted: (blockId: string) => Promise<boolean>;
  /** Saves a note; with `revise`, asks Manna to revise the block by it right away. */
  addNote: (body: CreateWorksheetCommentRequest, revise?: boolean) => Promise<boolean>;
  updateNote: (c: WorksheetComment, patch: UpdateWorksheetCommentRequest) => Promise<void>;
  deleteNote: (c: WorksheetComment) => Promise<void>;
  revise: (blockId: string, body: ReviseWorksheetBlockRequest) => Promise<boolean>;
  accept: (p: WsProposal) => Promise<boolean>;
  /** 放棄, or 知道了 for one that failed or went stale. */
  reject: (p: WsProposal) => Promise<void>;
  /** 再改一次: the same request again (the server sets the open proposal aside). */
  retry: (p: WsProposal) => Promise<boolean>;
  reload: () => void;
}

/**
 * One worksheet's notes and block revisions: loaded together, polled while a revision runs.
 * `worksheetId` null (no worksheet yet, or it is being generated) loads nothing.
 */
export function useBlockRevise(worksheetId: number | null, options: BlockReviseOptions = {}): BlockRevise {
  const [comments, setComments] = useState<WorksheetComment[]>([]);
  const [proposals, setProposals] = useState<WsProposal[]>([]);
  const [loadFailed, setLoadFailed] = useState(false);
  const [error, setError] = useState<BlockRevise["error"]>(null);
  const [busy, setBusy] = useState(false);
  const [seq, setSeq] = useState(0);
  const [outcomes, setOutcomes] = useState<Record<string, PictureOutcome[]>>({});
  // The worksheet version each block's 採用 produced.
  const [acceptedAt, setAcceptedAt] = useState<Record<string, number>>({});
  const optionsRef = useRef(options);
  useEffect(() => {
    optionsRef.current = options;
  });
  const alive = useRef(true);
  useEffect(() => {
    alive.current = true;
    return () => {
      alive.current = false;
    };
  }, []);

  const { reloadKey } = options;
  useEffect(() => {
    if (worksheetId === null) return undefined;
    let current = true;
    Promise.all([api.listWorksheetComments(worksheetId), api.listWorksheetProposals(worksheetId)])
      .then(([c, p]) => {
        if (!current) return;
        setComments(c);
        setProposals(p);
        setLoadFailed(false);
      })
      .catch(() => current && setLoadFailed(true));
    return () => {
      current = false;
    };
  }, [worksheetId, seq, reloadKey]);

  const running = proposals.some((p) => p.status === "running");
  // While a revision runs, ask again until it is done.
  usePoll(running && worksheetId !== null, async (signal) => {
    if (worksheetId === null) return false;
    const next = await api.listWorksheetProposals(worksheetId);
    if (!signal.aborted) setProposals(next);
      return next.some((proposal) => proposal.status === "running");
  }, () => blockReviseConfig.pollMs, { scope: worksheetId });

  const act = useCallback(
    async (blockId: string | null, work: () => Promise<void>, before = false): Promise<boolean> => {
      if (worksheetId === null) return false;
      setBusy(true);
      setError(null);
      try {
        if (before && optionsRef.current.beforeAction) {
          const failed = await optionsRef.current.beforeAction();
          if (failed) {
            if (alive.current) setError({ blockId, message: `沒有儲存成功，所以還沒送出：${failed}` });
            return false;
          }
        }
        await work();
        return true;
      } catch (err) {
        if (alive.current) setError({ blockId, message: errorMessage(err) });
        return false;
      } finally {
        if (alive.current) setBusy(false);
      }
    },
    [worksheetId],
  );

  const putProposal = (p: WsProposal) =>
    setProposals((prev) => [...prev.filter((x) => x.block_id !== p.block_id), p]);
  const putComment = (c: WorksheetComment) =>
    setComments((prev) => (prev.some((x) => x.id === c.id) ? prev.map((x) => (x.id === c.id ? c : x)) : [...prev, c]));

  const revise = (blockId: string, body: ReviseWorksheetBlockRequest) =>
    act(
      blockId,
      async () => {
        setOutcomes((prev) => Object.fromEntries(Object.entries(prev).filter(([k]) => k !== blockId)));
        setAcceptedAt((prev) => Object.fromEntries(Object.entries(prev).filter(([k]) => k !== blockId)));
        const p = await api.reviseWorksheetBlock(worksheetId!, blockId, body);
        // The instruction may say a lasting habit (「之後…」): Manna looks in the background.
        habitWordsSent();
        if (alive.current) putProposal(p);
      },
      true,
    );

  return {
    comments,
    proposals,
    loadFailed,
    error,
    busy,
    running,
    notesOf: (blockId) => comments.filter((c) => blockOfNote(c) === blockId && c.anchor.block_id !== null),
    proposalOf: (blockId) => proposals.find((p) => p.block_id === blockId),
    picturesOf: (blockId) => outcomes[blockId] ?? [],
    justAccepted: (blockId) => options.versionNo != null && acceptedAt[blockId] === options.versionNo,
    undoAccepted: (blockId) =>
      act(
        blockId,
        async () => {
          const next = await api.undoWorksheetBlock(worksheetId!, blockId);
          if (!alive.current) return;
          setAcceptedAt((prev) => Object.fromEntries(Object.entries(prev).filter(([k]) => k !== blockId)));
          setOutcomes((prev) => Object.fromEntries(Object.entries(prev).filter(([k]) => k !== blockId)));
          optionsRef.current.onUndone?.(next);
        },
        true,
      ),
    addNote: async (body, andRevise = false) => {
      let created: WorksheetComment | null = null;
      const saved = await act(body.block_id, async () => {
        created = await api.createWorksheetComment(worksheetId!, body);
        if (alive.current) putComment(created);
      });
      const note = created as WorksheetComment | null;
      if (!saved || !andRevise || !note) return saved;
      return revise(body.block_id, { comment_ids: [note.id] });
    },
    updateNote: async (c, patch) => {
      await act(blockOfNote(c), async () => {
        const next = await api.updateWorksheetComment(worksheetId!, c.id, patch);
        if (alive.current) putComment(next);
      });
    },
    deleteNote: async (c) => {
      await act(blockOfNote(c), async () => {
        await api.deleteWorksheetComment(worksheetId!, c.id);
        if (alive.current) setComments((prev) => prev.filter((x) => x.id !== c.id));
      });
    },
    revise,
    accept: (p) =>
      act(
        p.block_id,
        async () => {
          try {
            const done = await api.acceptWorksheetProposal(worksheetId!, p.id);
            if (!alive.current) return;
            // Adopting any attempt ends the round: the block's other attempts go too.
            setProposals((prev) => prev.filter((x) => x.block_id !== p.block_id));
            setOutcomes((prev) => ({ ...prev, [p.block_id]: done.pictures ?? [] }));
            setAcceptedAt((prev) => ({ ...prev, [p.block_id]: done.worksheet.version_no }));
            optionsRef.current.onApplied?.(done);
          } finally {
            // Notes are marked applied; a proposal that went stale says so.
            if (alive.current) setSeq((n) => n + 1);
          }
        },
        true,
      ),
    reject: async (p) => {
      await act(p.block_id, async () => {
        await api.rejectWorksheetProposal(worksheetId!, p.id);
        if (alive.current) setProposals((prev) => prev.filter((x) => x.id !== p.id));
      });
    },
    retry: (p) =>
      revise(p.block_id, {
        ...(p.instruction ? { instruction: p.instruction } : {}),
        ...(p.comment_ids.length > 0 ? { comment_ids: p.comment_ids } : {}),
        ...(p.whole_block ? { whole_block: true } : {}),
      }),
    reload: () => setSeq((n) => n + 1),
  };
}
