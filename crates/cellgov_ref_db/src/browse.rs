//! Archive queries bind operator input as SQLite parameters.

use cellgov_facts_archive::Status;
use cellgov_lv1_archive::{HYPERCALL_SITE, HYPERCALL_UNRESOLVED, REPOSITORY, REPOSITORY_READ};
use rusqlite::params;

use crate::keys::{address_key, row_key_sql, KeyKind};
use crate::source::{FACTS, LV1};
use crate::{QueryResult, RefDb, RefDbError};

impl RefDb {
    /// Lists hypercalls that match the firmware and state filters.
    ///
    /// # Errors
    ///
    /// Returns the SQLite error if the query fails.
    pub fn hypercalls(
        &self,
        fw: Option<&str>,
        state: Option<&str>,
    ) -> Result<QueryResult, RefDbError> {
        self.bound(
            "SELECT number, name, family, leaf, state FROM hypercall
             WHERE (?1 IS NULL OR (instr(?1, ',') = 0 AND instr(',' || fw || ',', ',' || ?1 || ',') > 0))
               AND (?2 IS NULL OR state = ?2) ORDER BY number",
            params![fw, state],
        )
    }

    /// Returns one hypercall and its sites in each kernel that calls it.
    ///
    /// # Errors
    ///
    /// Returns the SQLite error if the query fails.
    pub fn hypercall(&self, key: &str) -> Result<QueryResult, RefDbError> {
        self.bound(
            "SELECT h.number, h.name, h.inputs, h.outputs, h.family, h.leaf, h.state,
                    h.lv1_493, p.fw, s.pup_sha256, s.sites
             FROM hypercall h LEFT JOIN hypercall_site s USING (number)
             LEFT JOIN pup p USING (pup_sha256)
             WHERE h.number = ?1 OR h.name = ?2 ORDER BY h.number, p.fw, s.pup_sha256",
            params![key.parse::<i64>().ok(), key],
        )
    }

    /// Lists repository nodes and the firmware versions that supply their values.
    ///
    /// # Errors
    ///
    /// Returns the SQLite error if the query fails.
    pub fn repository(&self, fw: Option<&str>) -> Result<QueryResult, RefDbError> {
        self.bound(
            "SELECT node, lpar, fw, v1, v2, source FROM repository
             WHERE ?1 IS NULL OR (instr(?1, ',') = 0 AND instr(',' || fw || ',', ',' || ?1 || ',') > 0)
             ORDER BY node, lpar, fw",
            [fw],
        )
    }

    /// Returns the node values and each recorded read, including reads that LV1 refused.
    ///
    /// # Errors
    ///
    /// Returns the SQLite error if the query fails.
    pub fn node(&self, path: &str) -> Result<QueryResult, RefDbError> {
        self.bound(
            "SELECT node, lpar, fw, v1, v2, source, citation, section,
                    NULL AS pup_sha256, NULL AS pc, NULL AS lr, NULL AS state, NULL AS basis
             FROM repository WHERE node = ?1
             UNION ALL
             SELECT node, lpar, fw, v1, v2, NULL, NULL, NULL,
                    pup_sha256, pc, lr, state, basis
             FROM repository_read JOIN pup USING (pup_sha256) WHERE node = ?1
             ORDER BY fw, lpar, pup_sha256",
            [path],
        )
    }

    /// Finds hypercall sites and repository records by address or firmware.
    ///
    /// # Errors
    ///
    /// Returns the SQLite error if the query fails.
    pub fn find_lv1(
        &self,
        address: Option<u64>,
        fw: Option<&str>,
    ) -> Result<QueryResult, RefDbError> {
        let site_key = row_key_sql(&HYPERCALL_SITE, "s");
        let unresolved_key = row_key_sql(&HYPERCALL_UNRESOLVED, "u");
        let read_key = row_key_sql(&REPOSITORY_READ, "r");
        let repository_key = row_key_sql(&REPOSITORY, "n");
        let sql = format!(
            r#"WITH hits AS (
                 SELECT "table", row_key FROM ref_key
                 WHERE kind = ?3 AND lo = ?1 AND source = ?4
               ), records(kind, row_key, fw, pup_sha256, number, name, sites, lr) AS (
                 SELECT 'hypercall_site', {site_key}, p.fw, s.pup_sha256,
                        s.number, h.name, s.sites, NULL
                 FROM hypercall_site s JOIN pup p USING (pup_sha256)
                 LEFT JOIN hypercall h USING (number)
                 UNION ALL
                 SELECT 'hypercall_unresolved', {unresolved_key}, fw, pup_sha256, NULL, NULL, sites, NULL
                 FROM hypercall_unresolved u JOIN pup USING (pup_sha256) WHERE sites IS NOT NULL
                 UNION ALL
                 SELECT 'repository_read', {read_key},
                        fw, pup_sha256, NULL, node, pc, lr
                 FROM repository_read r JOIN pup USING (pup_sha256)
                 UNION ALL
                 SELECT 'repository', {repository_key},
                        fw, NULL, NULL, node, section, NULL FROM repository n
               )
               SELECT kind, fw, pup_sha256, number, name, sites, lr FROM records
               WHERE (?1 IS NULL OR (kind, row_key) IN (SELECT * FROM hits))
                 AND (?2 IS NULL OR (instr(?2, ',') = 0 AND instr(',' || fw || ',', ',' || ?2 || ',') > 0))
               ORDER BY fw, kind, pup_sha256, number, name, row_key"#
        );
        self.bound(
            &sql,
            params![
                address.map(address_key),
                fw,
                KeyKind::Address.label(),
                LV1.name
            ],
        )
    }

    /// Lists firmware releases in release order.
    ///
    /// # Errors
    ///
    /// Returns the SQLite error if the query fails.
    pub fn firmware(&self, fw: Option<&str>) -> Result<QueryResult, RefDbError> {
        self.bound(
            r#"SELECT * FROM firmware WHERE ?1 IS NULL OR fw = ?1 ORDER BY "order""#,
            [fw],
        )
    }

    /// Lists the PUPs that the archive holds for each release.
    ///
    /// # Errors
    ///
    /// Returns the SQLite error if the query fails.
    pub fn pups(&self, fw: Option<&str>) -> Result<QueryResult, RefDbError> {
        self.bound(
            "SELECT * FROM pup WHERE ?1 IS NULL OR fw = ?1 ORDER BY fw, pup_sha256",
            [fw],
        )
    }

    /// Lists each matching slot once.
    ///
    /// Specify `fw` to include the census class for that firmware version.
    ///
    /// # Errors
    ///
    /// Returns the SQLite error if the query fails.
    pub fn syscalls(
        &self,
        fw: Option<&str>,
        fidelity: Option<&str>,
        fragment: Option<&str>,
    ) -> Result<QueryResult, RefDbError> {
        self.bound(
            "WITH names AS (
               SELECT ordinal, group_concat(DISTINCT name ORDER BY name) AS names
               FROM name WHERE ?3 IS NULL OR instr(lower(name), lower(?3)) > 0 GROUP BY ordinal
             )
             SELECT h.ordinal, names, h.route, h.arm, h.fidelity, c.fw, c.class
             FROM handling h LEFT JOIN names USING (ordinal)
             LEFT JOIN census c ON c.ordinal = h.ordinal AND c.fw = ?1
             WHERE (?1 IS NULL OR c.fw IS NOT NULL) AND (?2 IS NULL OR h.fidelity = ?2)
               AND (?3 IS NULL OR names IS NOT NULL) ORDER BY h.ordinal",
            params![fw, fidelity, fragment],
        )
    }

    /// Accepts a decimal syscall slot number or an exact name from the archive.
    ///
    /// # Errors
    ///
    /// Returns the SQLite error if the query fails.
    pub fn syscall(&self, key: &str) -> Result<QueryResult, RefDbError> {
        self.bound(
            "WITH names AS (
               SELECT ordinal, group_concat(DISTINCT name ORDER BY name) AS names
               FROM name GROUP BY ordinal
             )
             SELECT h.ordinal, names, h.route, h.arm, h.fidelity, c.fw, c.class, c.target, c.dispatch,
                    b.packet, b.same_as, b.selector_slot, b.provenance_kind, b.provenance_ref,
                    b.witness, b.exception, b.arm_source
             FROM handling h LEFT JOIN names USING (ordinal)
             LEFT JOIN behavior b USING (ordinal) LEFT JOIN census c USING (ordinal)
             WHERE h.ordinal = ?1 OR h.ordinal IN (SELECT ordinal FROM name WHERE name = ?2)
             ORDER BY h.ordinal, c.fw",
            params![key.parse::<i64>().ok(), key],
        )
    }

    /// Lists facts that match all supplied filters.
    ///
    /// # Errors
    ///
    /// Returns the SQLite error if the query fails.
    pub fn facts(
        &self,
        tag: Option<&str>,
        image: Option<&str>,
        fw: Option<&str>,
        all: bool,
    ) -> Result<QueryResult, RefDbError> {
        self.bound(
            "SELECT * FROM fact WHERE (?1 IS NULL OR id IN (SELECT fact_id FROM fact_tag WHERE tag = ?1))
               AND (?2 IS NULL OR image = ?2) AND (?3 IS NULL OR fw = ?3)
               AND (?4 OR status != ?5) ORDER BY id",
            params![tag, image, fw, all, Status::Withdrawn.label()],
        )
    }

    /// Returns a fact with the citations and tags in key order.
    ///
    /// # Errors
    ///
    /// Returns the SQLite error if the query fails.
    pub fn fact(&self, id: &str, all: bool) -> Result<QueryResult, RefDbError> {
        self.bound(
            "SELECT f.*,
                    (SELECT group_concat(citation, ' | ' ORDER BY citation) FROM fact_citation WHERE fact_id = f.id) AS citations,
                    (SELECT group_concat(tag, ' | ' ORDER BY tag) FROM fact_tag WHERE fact_id = f.id) AS tags
             FROM fact f WHERE id = ?1 AND (?2 OR status != ?3)",
            params![id, all, Status::Withdrawn.label()],
        )
    }

    /// Finds facts whose address ranges overlap the inclusive search range.
    ///
    /// # Errors
    ///
    /// Returns the SQLite error if the query fails.
    pub fn find_facts(&self, lo: u64, hi: u64, all: bool) -> Result<QueryResult, RefDbError> {
        self.bound(
            "SELECT f.* FROM ref_key k JOIN fact f ON f.id = k.row_key
             WHERE k.source = ?4 AND k.kind = ?5 AND k.lo <= ?2 AND k.hi >= ?1
               AND (?3 OR f.status != ?6) ORDER BY f.id",
            params![
                address_key(lo),
                address_key(hi),
                all,
                FACTS.name,
                KeyKind::Address.label(),
                Status::Withdrawn.label()
            ],
        )
    }
}
