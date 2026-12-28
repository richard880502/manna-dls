// The research dashboard's 採用與說明 page (#713): every 大題 a teacher adopted from another teacher,
// whether the author's explanation was available and opened, and what happened to it afterwards.
// Opening only says the explanation was shown; whether its reason was followed is for a person to judge.
import { Fragment, useCallback, useState } from "react";
import { research, type AdoptionEdit, type AdoptionItem, type AdoptionState, type AdoptionWords } from "./client";
import { Download, LoadState, Pager, useLoad } from "./Dashboard";
import { blockText, dateTimeOf } from "./dashboardModel";

const PAGE = 30;
const STATES: [AdoptionState | null, string][] = [
  [null, "全部"], ["none", "無說明可開"], ["unopened", "有說明，尚未開啟"], ["opened", "已開啟"],
];
const stateLabel = (state: AdoptionState) => STATES.find(([value]) => value === state)?.[1] ?? state;

/** worksheet_versions.cause, as the teacher's 版本紀錄 words it. */
const CAUSES: Record<string, string> = {
  created: "建立", generate: "整份重新產生", differentiate: "差異化學習單", regenerate: "重新產生一區",
  revise: "請 Manna 修改", edit: "手動編輯", undo: "復原", vocabulary: "字詞", pictures: "圖片",
  restore: "採用過往版本",
};
const SOURCES: Record<AdoptionWords["source"], string> = {
  comment: "註記", block_request: "改這一區的要求", decision: "採用或不採用的理由", chat: "備課對話",
};
/** teacher_decisions.reason. */
const REASONS: Record<string, string> = {
  source_problem: "來源有問題", curriculum_mismatch: "不符合課綱", not_feasible: "課堂上做不到",
  unclear: "看不懂", better_idea: "有更好的想法", other: "其他",
};

const count = new Intl.NumberFormat("zh-TW");

/** Before or after the first opening; nothing when the explanation was never opened. */
function When({ after }: { after: boolean | null }) {
  return after === null ? null : <span className="research-tag">{after ? "開啟說明後" : "開啟說明前"}</span>;
}

function Items({ items }: { items: AdoptionItem[] }) {
  if (!items.length) return <p className="research-muted">採用時作者沒有分享這一大題的歷程。</p>;
  return (
    <ul className="research-records">
      {items.map((item) => (
        <li key={item.item_id}>
          <p><strong>{item.group_label}｜{item.label}</strong>{" "}
            <span className="research-tag">{item.own ? "作者的說明" : "不算說明"}</span></p>
          {item.parts.map((part, index) => (
            <pre key={index}>{part.heading ? `${part.heading}\n` : ""}{part.text}</pre>
          ))}
        </li>
      ))}
    </ul>
  );
}

function Edits({ edits }: { edits: AdoptionEdit[] }) {
  if (!edits.length) return <p className="research-muted">採用後沒有改過這一大題。</p>;
  return (
    <ol className="research-records">
      {edits.map((edit) => {
        const [before, after] = [blockText(edit.before), blockText(edit.after)];
        return (
          <li key={edit.version_no}>
            <p><strong>第 {edit.version_no} 版｜{edit.automatic ? "Manna 自動配合新課文" : CAUSES[edit.cause] ?? edit.cause}</strong>{" "}
              <time className="research-muted" dateTime={edit.at}>{dateTimeOf(edit.at)}</time>{" "}
              <When after={edit.after_opening} /></p>
            {before === after ? (
              <p className="research-muted">題目文字沒有變，改的是圖片、層級或其他設定。完整內容請下載 JSONL。</p>
            ) : (
              <div className="research-compare">
                <div><h5>修改前</h5><pre>{before || "（原本沒有這一大題）"}</pre></div>
                <div><h5>修改後</h5><pre>{after || "（刪掉了這一大題）"}</pre></div>
              </div>
            )}
          </li>
        );
      })}
    </ol>
  );
}

function Words({ words }: { words: AdoptionWords[] }) {
  if (!words.length) return <p className="research-muted">採用後沒有留下註記、修改要求或對話。</p>;
  return (
    <ul className="research-records">
      {words.map((word, index) => (
        <li key={index}>
          <p><strong>{SOURCES[word.source]}</strong>{" "}
            <time className="research-muted" dateTime={word.at}>{dateTimeOf(word.at)}</time>{" "}
            {word.whole_worksheet && <span className="research-tag">針對整份學習單</span>}
            <When after={word.after_opening} /></p>
          {word.reason && <p>選擇的理由：{REASONS[word.reason] ?? word.reason}</p>}
          {word.text && <pre>{word.text}</pre>}
        </li>
      ))}
    </ul>
  );
}

function AdoptionDetails({ token, id, reauthenticate, openWorksheet }: {
  token: string; id: number; reauthenticate: () => void; openWorksheet: (worksheet: number) => void;
}) {
  const load = useCallback((signal: AbortSignal) => research.explanation(token, id, signal), [token, id]);
  const { value, error, retry } = useLoad(load, reauthenticate);
  if (!value) return <LoadState error={error} retry={retry} />;
  return (
    <div className="research-detail">
      <p><strong>理由是否沿用：{value.reason_reuse}</strong></p>
      <p className="research-muted">「已開啟」只表示說明曾經顯示在畫面上，不代表接手教師照著原作者的理由做。</p>
      <h4>採用時可以看到的內容</h4>
      <Items items={value.items} />
      <h4>採用後的修改</h4>
      <Edits edits={value.edits} />
      <h4>接手教師寫的話</h4>
      <Words words={value.words} />
      <button type="button" className="research-link" onClick={() => openWorksheet(value.copy_id)}>
        看這份副本的製作歷程
      </button>
    </div>
  );
}

export function Explanations({ token, reauthenticate, openWorksheet }: {
  token: string;
  reauthenticate: () => void;
  openWorksheet: (worksheet: number) => void;
}) {
  const [state, setState] = useState<AdoptionState | null>(null);
  const [offset, setOffset] = useState(0);
  const [opened, setOpened] = useState<number | null>(null);
  const load = useCallback((signal: AbortSignal) => research.explanations(token, state, offset, PAGE, signal),
    [token, state, offset]);
  const { value, error, retry } = useLoad(load, reauthenticate);
  const show = (next: AdoptionState | null, start: number) => {
    setState(next);
    setOffset(start);
    setOpened(null);
  };
  const summary = value?.summary;
  return (
    <section className="research-panel research-explanations">
      <h2>採用與說明</h2>
      {summary && (
        <p>採用 {count.format(summary.adoptions)} 題，有說明 {count.format(summary.unopened + summary.opened)} 題，已開啟{" "}
          {count.format(summary.opened)} 題，開啟率{" "}
          {summary.open_rate === null ? "—" : `${Math.round(summary.open_rate * 100)}%`}
          <span className="research-muted">（無說明可開的 {count.format(summary.none)} 題不算進開啟率）</span></p>
      )}
      <Download token={token} target={{ kind: "explanations" }} refusal={null} reauthenticate={reauthenticate} />
      <div className="research-controls" role="group" aria-label="狀態">
        {STATES.map(([option, text]) => (
          <button key={text} type="button" aria-pressed={state === option} onClick={() => show(option, 0)}>{text}</button>
        ))}
      </div>
      {!value ? <LoadState error={error} retry={retry} /> : !value.items.length ? (
        <p className="research-muted">{state === null ? "目前沒有老師採用別人的大題。" : "沒有這個狀態的紀錄。"}</p>
      ) : (
        <div className="research-table-wrap">
          <table className="research-table">
            <caption className="research-sr">每一列是一個採用的大題；點接手教師看說明內容和後續修改</caption>
            <thead>
              <tr>
                <th scope="col">接手教師</th><th scope="col">採用時間</th><th scope="col">來源作者與學習單版本</th>
                <th scope="col">大題</th><th scope="col">狀態</th><th scope="col">首次開啟</th>
              </tr>
            </thead>
            <tbody>
              {value.items.map((row) => (
                <Fragment key={row.id}>
                  <tr>
                    <th scope="row">
                      <button type="button" className="research-link" aria-expanded={opened === row.id}
                        onClick={() => setOpened((id) => id === row.id ? null : row.id)}>{row.adopter_research_id}</button>
                      {!row.adopter_exportable && <>{" "}<span className="research-tag">不能匯出</span></>}
                    </th>
                    <td><time dateTime={row.adopted_at}>{dateTimeOf(row.adopted_at)}</time></td>
                    <td className="is-wrapped">{row.author_research_id}｜{row.source_title || "未命名學習單"} 第 {row.source_version_no} 版</td>
                    <td className="is-wrapped">{row.block_title || row.block_id}</td>
                    <td>{stateLabel(row.state)}</td>
                    <td>{row.first_opened_at
                      ? <time dateTime={row.first_opened_at}>{dateTimeOf(row.first_opened_at)}</time> : "—"}</td>
                  </tr>
                  {opened === row.id && (
                    <tr className="research-opened">
                      <td colSpan={6}>
                        <AdoptionDetails token={token} id={row.id} reauthenticate={reauthenticate}
                          openWorksheet={openWorksheet} />
                      </td>
                    </tr>
                  )}
                </Fragment>
              ))}
            </tbody>
          </table>
        </div>
      )}
      {value && <Pager offset={offset} next={value.next_offset}
        back={() => show(state, Math.max(0, offset - PAGE))} forward={(next) => show(state, next)} />}
    </section>
  );
}
