#[derive(Debug, Clone, PartialEq)]
pub struct Program {
    pub commands: Vec<Command>,
    pub statements: Vec<Statement>,
    pub parameters: Vec<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Command {
    pub name: String,
    pub parameters: Vec<Parameter>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Parameter {
    Positional(Value),
    Named(String, Value),
}

#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    StringLiteral(String),
    Keyword(String),
    Identifier(String),
    Variable(String),
    List(Vec<Value>),
}

#[derive(Debug, Clone, PartialEq)]
pub enum Statement {
    Command(Command),
    If {
        condition: Condition,
        then_branch: Vec<Statement>,
        else_branch: Vec<Statement>,
    },
    MonMsg {
        msgid: String,
        exec: Option<Command>,
    },
    While {
        condition: Condition,
        body: Vec<Statement>,
        until: bool,
    },
}

#[derive(Debug, Clone, PartialEq)]
pub enum Condition {
    Logical(String),
    Relational {
        left: Value,
        operator: String,
        right: Value,
    },
    And(Box<Condition>, Box<Condition>),
    Or(Box<Condition>, Box<Condition>),
    Not(Box<Condition>),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RelationalOperator {
    Eq,
    Ne,
    Gt,
    Lt,
    Ge,
    Le,
}

impl RelationalOperator {
    pub fn parse(operator: &str) -> Option<Self> {
        match operator {
            "*EQ" | "=" | "EQ" => Some(Self::Eq),
            "*NE" | "<>" | "NE" => Some(Self::Ne),
            "*GT" | ">" | "GT" => Some(Self::Gt),
            "*LT" | "<" | "LT" => Some(Self::Lt),
            "*GE" | ">=" | "GE" => Some(Self::Ge),
            "*LE" | "<=" | "LE" => Some(Self::Le),
            _ => None,
        }
    }
}
