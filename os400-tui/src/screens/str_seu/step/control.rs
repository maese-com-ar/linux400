//! Resolve all nested control transfers, including forward branches, before
//! exposing a runnable session to the editor.
use super::*;

fn known(name: &str, names: &BTreeSet<&str>) -> Result<()> {
    if names.contains(name) {
        Ok(())
    } else {
        Err(format!("undefined {name}"))
    }
}

impl Expr {
    fn check(&self, names: &BTreeSet<&str>) -> Result<()> {
        match self {
            Self::Literal(_) => Ok(()),
            Self::Var(name) => known(name, names),
            Self::Binary(_, left, right) => left.check(names).and_then(|()| right.check(names)),
            Self::Truth(condition) => condition.check(names),
        }
    }
}
impl Condition {
    fn check(&self, names: &BTreeSet<&str>) -> Result<()> {
        match self {
            Self::Compare(left, _, right) => left.check(names).and_then(|()| right.check(names)),
            Self::And(left, right) | Self::Or(left, right) => {
                left.check(names).and_then(|()| right.check(names))
            }
            Self::Not(inner) => inner.check(names),
        }
    }
}

enum Block {
    If { pending: usize, has_else: bool },
    Loop { test: usize, leaves: Vec<usize> },
}

#[derive(Default)]
pub(super) struct Builder {
    code: Vec<Instruction>,
    blocks: Vec<Block>,
    names: BTreeSet<String>,
}
impl Builder {
    pub(super) fn define(
        &mut self,
        line: usize,
        name: String,
        kind: Kind,
        expr: Expr,
    ) -> Result<()> {
        if !self.blocks.is_empty()
            || self.names.len() >= 128
            || name.len() > 32
            || name.is_empty()
            || !self.names.insert(name.clone())
        {
            return Err(format!(
                "Line {line}  Use distinct top-level names, up to 32 bytes and 128 variables."
            ));
        }
        self.emit(line, Action::Define(name, kind, expr));
        Ok(())
    }
    pub(super) fn emit(&mut self, line: usize, action: Action) -> usize {
        self.code.push(Instruction { line, action });
        self.code.len() - 1
    }
    fn patch(&mut self, index: usize) -> Result<()> {
        let destination = self.code.len();
        match &mut self.code[index].action {
            Action::Branch(_, target) | Action::Jump(target) => *target = destination,
            _ => return Err("Invalid branch".into()),
        }
        Ok(())
    }
    pub(super) fn begin(&mut self, line: usize, cond: Condition, is_loop: bool) -> Result<()> {
        if self.blocks.len() >= 24 {
            return Err(format!("Line {line}  More than 24 nested blocks"));
        }
        let test = self.emit(line, Action::Branch(cond, usize::MAX));
        self.blocks.push(if is_loop {
            Block::Loop {
                test,
                leaves: Vec::new(),
            }
        } else {
            Block::If {
                pending: test,
                has_else: false,
            }
        });
        Ok(())
    }
    pub(super) fn alternative(&mut self, line: usize) -> Result<()> {
        let Some(Block::If {
            pending,
            has_else: false,
        }) = self.blocks.pop()
        else {
            return Err(format!("Line {line}  ELSE needs a matching IF"));
        };
        let end = self.emit(0, Action::Jump(usize::MAX));
        self.patch(pending)?;
        self.blocks.push(Block::If {
            pending: end,
            has_else: true,
        });
        Ok(())
    }
    pub(super) fn end(&mut self, line: usize, is_loop: Option<bool>) -> Result<()> {
        match self.blocks.pop() {
            Some(Block::If { pending, .. }) if is_loop != Some(true) => self.patch(pending),
            Some(Block::Loop { test, leaves }) if is_loop != Some(false) => {
                self.emit(0, Action::Jump(test));
                self.patch(test)?;
                for jump in leaves {
                    self.patch(jump)?;
                }
                Ok(())
            }
            _ => Err(format!("Line {line}  Unmatched block ending")),
        }
    }
    pub(super) fn in_block(&self) -> bool {
        !self.blocks.is_empty()
    }
    pub(super) fn transfer(&mut self, line: usize, leave: bool) -> Result<()> {
        let Some(Block::Loop { test, leaves }) = self
            .blocks
            .iter_mut()
            .rev()
            .find(|b| matches!(b, Block::Loop { .. }))
        else {
            return Err(format!("Line {line}  No enclosing loop"));
        };
        let jump = if leave {
            leaves.push(self.code.len());
            usize::MAX
        } else {
            *test
        };
        self.emit(line, Action::Jump(jump));
        Ok(())
    }
    pub(super) fn finish(self) -> Result<Vec<Instruction>> {
        if !self.blocks.is_empty() {
            return Err("Unclosed control block".into());
        }
        if self.code.iter().any(
            |i| matches!(i.action, Action::Branch(_,to)|Action::Jump(to) if to>self.code.len()),
        ) {
            return Err("Unresolved branch".into());
        }
        // Validate the whole program even when a branch will never be taken.
        // Only earlier, top-level definitions can supply a value.
        let mut names = BTreeSet::new();
        for Instruction { line, action } in &self.code {
            match action {
                Action::Define(name, _, value) => value.check(&names).map(|()| {
                    names.insert(name.as_str());
                }),
                Action::Set(name, expr) => known(name, &names).and_then(|()| expr.check(&names)),
                Action::Write(fields) => fields.iter().try_for_each(|expr| expr.check(&names)),
                Action::Branch(test, _) => test.check(&names),
                Action::Return(Some(expr)) => expr.check(&names),
                Action::Jump(_) | Action::Return(None) => Ok(()),
            }
            .map_err(|err| format!("Line {line}  {err}"))?;
        }
        Ok(self.code)
    }
}
