//! Already-rendered, bounded SQL requests on the SAME facade. No connection,
//! SQL interpolation, implicit transaction/cursor control or caller-frame mutation.
use crate::*;
fn local(state: SqlState, s: &str) -> Failure {
    Failure::new(Some(state), Origin::Session, Effect::NotSent, s)
}
fn protocol(s: &str) -> Failure {
    Failure::new(
        Some(SqlState::PROTOCOL),
        Origin::Backend,
        Effect::Unknown,
        s,
    )
}
impl<D: Driver> Session<D> {
    fn raw_request(&self, r: &Request<'_>) -> Result<(), Failure> {
        self.available()?;
        if r.query.trim().is_empty()
            || r.query.len() > 131072
            || r.query.contains('\0')
            || r.parameters.len() > 256
            || r.limits.columns == 0
            || r.limits.columns > self.limits.columns
            || r.limits.cell_bytes == 0
            || r.limits.cell_bytes > self.limits.cell_bytes
            || r.limits.result_bytes == 0
            || r.limits.result_bytes > self.limits.result_bytes
            || r.expected_columns > r.limits.columns
            || ((!matches!(r.mode, Mode::SelectInto | Mode::CursorSelect))
                != (r.expected_columns == 0))
        {
            return Err(local(SqlState::ARGUMENT, "Raw SQL request mode/bounds"));
        }
        let mut n = r.query.len();
        for p in r.parameters.iter().filter_map(|p| p.text.as_ref()) {
            n += p.len();
            if p.contains('\0') || p.len() > 65536 || n > 131072 {
                return Err(local(SqlState::LIMIT, "Raw SQL parameter bound"));
            }
        }
        Ok(())
    }
    fn raw_reply(
        reply: Reply,
        columns: usize,
        limits: Limits,
        max_rows: usize,
    ) -> Result<Reply, Failure> {
        match &reply {
            Reply::Command { .. } if columns == 0 => (),
            Reply::Rows { columns: c, rows }
                if columns > 0 && *c == columns && rows.len() <= max_rows =>
            {
                let mut size = 0usize;
                for row in rows {
                    if row.len() != columns {
                        return Err(protocol("Raw SQL row width"));
                    }
                    for cell in row {
                        let n = cell.as_ref().map_or(4, String::len);
                        size = size.saturating_add(n.saturating_add(4));
                        if n > limits.cell_bytes || size > limits.result_bytes {
                            return Err(protocol("Raw SQL result bound"));
                        }
                    }
                }
            }
            _ => return Err(protocol("Raw SQL result kind/shape")),
        }
        Ok(reply)
    }
    pub fn execute_raw(&mut self, request: Request<'_>) -> Result<Reply, Failure> {
        let result = (|| {
            self.raw_request(&request)?;
            if request.mode == Mode::CursorSelect {
                return Err(local(
                    SqlState::ARGUMENT,
                    "Use explicit OPEN for cursor query",
                ));
            }
            let columns = request.expected_columns;
            let limits = request.limits;
            let reply = self.driver.execute(request)?;
            Self::raw_reply(reply, columns, limits, 1000)
        })();
        self.finish(result)
    }
    pub fn open_raw(&mut self, request: Request<'_>) -> Result<Cursor, Failure> {
        let result = (|| {
            self.active()?;
            self.raw_request(&request)?;
            if !matches!(request.mode, Mode::SelectInto | Mode::CursorSelect)
                || self.cursors.len() + self.raw_cursors.len() >= 64
            {
                return Err(local(SqlState::CURSOR, "Raw OPEN query/cursor capacity"));
            }
            let columns = request.expected_columns;
            let limits = request.limits;
            let name = CursorName(self.next_cursor);
            self.next_cursor = self
                .next_cursor
                .checked_add(1)
                .ok_or_else(|| local(SqlState::LIMIT, "Cursor identifier exhausted"))?;
            self.driver.open_cursor(name, request)?;
            if self.driver.transaction_state() != TransactionState::Active {
                return Err(protocol("Raw OPEN transaction acknowledgement"));
            }
            self.raw_cursors.insert(name, (columns, limits));
            Ok(Cursor {
                owner: self.owner.clone(),
                name,
            })
        })();
        self.finish(result)
    }
    fn raw_cursor(&self, c: &Cursor) -> Result<(usize, Limits), Failure> {
        if !Arc::ptr_eq(&self.owner, &c.owner) {
            return Err(local(SqlState::CURSOR, "Cursor belongs to another facade"));
        }
        self.raw_cursors
            .get(&c.name)
            .copied()
            .ok_or_else(|| local(SqlState::CURSOR, "Raw cursor closed/ended or typed cursor"))
    }
    pub fn fetch_raw(
        &mut self,
        c: &Cursor,
        columns: usize,
        limits: Limits,
    ) -> Result<Reply, Failure> {
        let result = (|| {
            self.active()?;
            let (expected, original) = self.raw_cursor(c)?;
            if columns != expected
                || columns > limits.columns
                || limits.columns == 0
                || limits.columns > original.columns
                || limits.cell_bytes == 0
                || limits.cell_bytes > original.cell_bytes
                || limits.result_bytes == 0
                || limits.result_bytes > original.result_bytes
            {
                return Err(local(SqlState::COUNT, "Raw FETCH schema/bounds changed"));
            }
            let r = self.driver.fetch_cursor(c.name, columns, limits)?;
            if self.driver.transaction_state() != TransactionState::Active {
                return Err(protocol("Raw FETCH transaction acknowledgement"));
            }
            Self::raw_reply(r, columns, limits, 1)
        })();
        self.finish(result)
    }
    pub fn close_raw(&mut self, c: &Cursor) -> Result<(), Failure> {
        let result = (|| {
            self.active()?;
            self.raw_cursor(c)?;
            self.driver.close_cursor(c.name)?;
            if self.driver.transaction_state() != TransactionState::Active {
                return Err(protocol("Raw CLOSE transaction acknowledgement"));
            }
            self.raw_cursors.remove(&c.name);
            Ok(())
        })();
        self.finish(result)
    }
}
