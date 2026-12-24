import { api } from "../../api/client";
import type { HiddenExample } from "../../api/types";
import { shelfName, shelfOf } from "../../lib/realExamples";
import { useAction } from "../../lib/useAction";
import { useLoad } from "../../lib/useLoad";
import { dateTime } from "../../lib/time";
import { MetaList } from "../MetaList";
import { ErrorText, LoadError, Loading } from "../common";

/** 找例句 leaves these out, until someone shows them again. */
export function HiddenExamplesSection() {
  const { data, error, reload, setData } = useLoad(() => api.knowledge.hiddenExamples());
  return (
    <section className="section" aria-labelledby="kb-hidden-heading">
      <h2 id="kb-hidden-heading">隱藏的例句</h2>
      {error ? (
        <LoadError message={error} retry={reload} />
      ) : !data ? (
        <Loading />
      ) : data.items.length === 0 ? (
        <p className="quiet-note">沒有隱藏的例句。</p>
      ) : (
        <ul className="rows is-compact" aria-label="隱藏的例句">
          {data.items.map((item) => (
            <HiddenRow
              key={item.key}
              item={item}
              onShown={() => setData((now) => now && { items: now.items.filter((i) => i.key !== item.key) })}
            />
          ))}
        </ul>
      )}
    </section>
  );
}

function HiddenRow({ item, onShown }: { item: HiddenExample; onShown: () => void }) {
  const { busy, error, run } = useAction();
  async function show() {
    const done = await run(() => api.knowledge.setExampleHidden(item.key, false));
    if (done.ok) onShown();
  }
  return (
    <li className="row">
      <div>
        <p lang="en" className="kb-hidden-text">
          {item.text}
        </p>
        <MetaList className="meta" items={[shelfName(shelfOf(item)), dateTime(item.hidden_at)]} />
        <ErrorText message={error} />
      </div>
      <p className="side">
        <button
          type="button"
          className="secondary-button"
          disabled={busy}
          aria-label={`恢復顯示：${item.text}`}
          onClick={() => void show()}
        >
          恢復顯示
        </button>
      </p>
    </li>
  );
}
