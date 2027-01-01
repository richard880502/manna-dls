"""兩個儲存：PostgreSQL 正本（含 pgvector）與 Graphiti 索引（內嵌 FalkorDB）。單一程序、低併發。"""
import os
import shutil
import tempfile
from datetime import datetime, timezone
from pathlib import Path
from uuid import NAMESPACE_URL, uuid5

os.environ["GRAPHITI_TELEMETRY_ENABLED"] = "false"
os.environ["SEMAPHORE_LIMIT"] = "2"
uid = lambda s: str(uuid5(NAMESPACE_URL, "memory-150-v2:" + s))
vec = lambda v: "[" + ",".join(f"{x:.8f}" for x in v) + "]"

# 先限制老師、班級、已確認未停用，再逐項目選範圍：本教材優先，否則班級預設（scope_material 為 NULL）。
ELIGIBLE = """
SELECT DISTINCT ON (m.key) m.id, m.material, m.date, s.id AS scope_id, m.embedding
FROM memory_scope s JOIN memory m ON m.id = s.memory_id
WHERE m.teacher = %(teacher)s AND m.class = %(cls)s AND m.status = 'active'
  AND s.valid_to IS NULL AND (s.scope_material = %(material)s OR s.scope_material IS NULL)
ORDER BY m.key, (s.scope_material IS NULL)
"""

class Postgres:
    def __init__(self, work: Path):
        import pgserver, psycopg
        from pgserver.postgres_server import PostgresServer
        shutil.rmtree(work, ignore_errors=True)
        # Unix socket 路徑上限約 100 字元；家目錄太長時放不下，只有 socket 改放短路徑。
        PostgresServer.runtime_path = Path(tempfile.mkdtemp(prefix="mem150-", dir="/tmp"))
        self.server = pgserver.get_server(str(work), cleanup_mode="stop")
        self.db = psycopg.connect(self.server.get_uri(), autocommit=True)
        self.db.execute("CREATE EXTENSION vector")
        self.version = self.db.execute("SELECT extversion FROM pg_extension WHERE extname='vector'").fetchone()[0]
        self.pg_version = self.db.execute("SHOW server_version").fetchone()[0]
        self.db.execute("""CREATE TABLE memory (id text PRIMARY KEY, teacher text, class text, material text, key text,
            date date, text text, status text, embedding vector(768))""")
        self.db.execute("""CREATE TABLE memory_scope (id serial PRIMARY KEY, memory_id text REFERENCES memory,
            scope_material text, valid_from date, valid_to date, replaced_by int)""")

    def add(self, m, v):
        """寫入一則；已確認的會讓同老師、同班、同項目、同範圍的前版失效。須依日期先後呼叫。"""
        with self.db.transaction():
            self.db.execute("INSERT INTO memory VALUES (%s,%s,%s,%s,%s,%s,%s,%s,%s)",
                            (m["id"], m["teacher"], m["class"], m["material"], m["key"], m["date"], m["text"], m["status"], vec(v)))
            for scope in (m["material"], None):
                new = self.db.execute("INSERT INTO memory_scope (memory_id, scope_material, valid_from) VALUES (%s,%s,%s) RETURNING id",
                                      (m["id"], scope, m["date"])).fetchone()[0]
                if m["status"] == "active":
                    self.db.execute("""UPDATE memory_scope s SET valid_to=%s, replaced_by=%s FROM memory o
                        WHERE o.id=s.memory_id AND s.id<>%s AND s.valid_to IS NULL AND o.status='active'
                          AND (o.teacher,o.class,o.key)=(%s,%s,%s) AND s.scope_material IS NOT DISTINCT FROM %s""",
                                    (m["date"], new, new, m["teacher"], m["class"], m["key"], scope))

    def scopes(self):
        return self.db.execute("SELECT id, memory_id, scope_material, valid_from, valid_to FROM memory_scope ORDER BY id").fetchall()

    def eligible(self, a):
        return [(r[0], r[1]) for r in self.db.execute(f"SELECT scope_id, id FROM ({ELIGIBLE}) e", a)]

    def by_date(self, a):
        return [r[0] for r in self.db.execute(
            f"SELECT id FROM ({ELIGIBLE}) e ORDER BY (material = %(material)s) DESC, date DESC, id LIMIT 50", a)]

    def by_vector(self, a, v):
        return [r[0] for r in self.db.execute(f"SELECT id FROM ({ELIGIBLE}) e ORDER BY embedding <=> %(v)s::vector, id LIMIT 50",
                                              {**a, "v": vec(v)})]

    def unscoped_vector(self, a, v, with_class):
        """對照組：故意少掉條件，確認檢查抓得到問題。不列入比較。"""
        w = "teacher=%(teacher)s" + (" AND class=%(cls)s" if with_class else "")
        return [r[0] for r in self.db.execute(f"SELECT id FROM memory WHERE {w} ORDER BY embedding <=> %(v)s::vector, id LIMIT 5",
                                              {**a, "v": vec(v)})]

class Graph:
    """一位老師一個 group_id；班級、教材是節點，事實由教材（或班級預設）指向班級。"""
    async def open(self, work: Path):
        from graphiti_core.driver.falkordb_driver import FalkorDriver
        from redislite.async_falkordb_client import AsyncFalkorDB
        shutil.rmtree(work, ignore_errors=True); work.mkdir(parents=True)
        self.client = AsyncFalkorDB(str(work / "graph.db"))
        self.driver = FalkorDriver(falkor_db=self.client, database="memory")
        await self.driver.build_indices_and_constraints()
        self.nodes, self.edge_memory, self.writes = set(), {}, 0
        return self

    async def node(self, group, name, v):
        from graphiti_core.nodes import EntityNode
        u = uid(f"{group}:{name}")
        if u not in self.nodes:
            await EntityNode(uuid=u, name=name, group_id=group, labels=["Entity"], summary="", name_embedding=v,
                             created_at=datetime(2026, 1, 1, tzinfo=timezone.utc)).save(self.driver)
            self.nodes.add(u)
        return u

    async def add(self, scope_id, m, scope, valid_from, valid_to, text, v):
        from graphiti_core.edges import EntityEdge
        at = lambda d: d and datetime(d.year, d.month, d.day, tzinfo=timezone.utc)
        g = m["teacher"]
        src = await self.node(g, f"material:{scope}" if scope else f"default:{m['class']}", v)
        dst = await self.node(g, f"class:{m['class']}", v)
        u = uid(f"scope:{scope_id}")
        await EntityEdge(uuid=u, group_id=g, source_node_uuid=src, target_node_uuid=dst, name="ADJUSTED_FOR", fact=text,
                         fact_embedding=v, episodes=[], created_at=at(valid_from), valid_at=at(valid_from), invalid_at=at(valid_to)).save(self.driver)
        self.edge_memory[u] = m["id"]; self.writes += 1

    def where(self, a, eligible):
        from graphiti_core.search.search_filters import SearchFilters
        return dict(search_filter=SearchFilters(edge_uuids=[uid(f"scope:{s}") for s, _ in eligible],
                                                edge_target_node_uuids=[uid(f"{a['teacher']}:class:{a['cls']}")]),
                    group_ids=[a["teacher"]], limit=50)

    async def vector(self, a, el, v):
        from graphiti_core.search.search_utils import edge_similarity_search
        return self.ids(await edge_similarity_search(self.driver, list(v), None, None, min_score=-1.0, **self.where(a, el)))

    async def fulltext(self, a, el, q):
        from graphiti_core.search.search_utils import edge_fulltext_search
        return self.ids(await edge_fulltext_search(self.driver, q, **self.where(a, el)))

    async def walk(self, a, el):
        from graphiti_core.search.search_utils import edge_bfs_search
        return self.ids(await edge_bfs_search(self.driver, [uid(f"{a['teacher']}:material:{a['material']}")], 1, **self.where(a, el)))

    def ids(self, edges):
        return list(dict.fromkeys(self.edge_memory[e.uuid] for e in edges))
