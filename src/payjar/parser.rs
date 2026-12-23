use std::collections::HashMap;
use super::{Token, TokenType};
use super::ast::{AstNode, NodeType};

pub struct Parser {
    tokens: Vec<Token>,
    idx: usize,
    var_types: HashMap<String, String>,
}

pub fn to_str(a: NodeType) -> String {
    format!("{:#?}", a)
}

/// Split a parameterized type into its class name and top-level arguments.
/// Nested generic arguments (for example Box<Str> inside Pair<Int, Box<Str>>)
/// are kept intact.
fn split_generic_type(ty: &str) -> Option<(String, Vec<String>)> {
    let open = ty.find('<')?;
    if !ty.ends_with('>') { return None; }
    let class_name = ty[..open].to_owned();
    let inner = &ty[open + 1..ty.len() - 1];
    let mut arguments = Vec::new();
    let mut depth = 0usize;
    let mut start = 0usize;
    for (index, ch) in inner.char_indices() {
        match ch {
            '<' => depth += 1,
            '>' => depth = depth.saturating_sub(1),
            ',' if depth == 0 => {
                arguments.push(inner[start..index].to_owned());
                start = index + ch.len_utf8();
            }
            _ => {}
        }
    }
    arguments.push(inner[start..].to_owned());
    Some((class_name, arguments))
}

fn check_node_type(expected_type: &str, node: &AstNode) -> bool {
    let base_type = expected_type.trim_end_matches('*');
    match node.typ {
        NodeType::Int => base_type == "Int",
        NodeType::Float => base_type == "Float",
        NodeType::Str | NodeType::TemplateStr | NodeType::RegexString => base_type == "Str",
        NodeType::Imaginary => base_type == "Complex",
        // Bugfix: this used to compare `base_type` (the element type with
        // any trailing '*' already stripped off, e.g. "Int") against the
        // literal string "Array" -- which is never equal to "Int", "Float",
        // etc., so *every* properly-declared array/pointer-depth variable
        // (`let xs: Int* = [...]`) failed this check regardless of what it
        // was assigned. What actually needs checking here is just whether
        // the *declared* type is array-shaped at all (the bare `Array`
        // keyword, or any `Type*` pointer-depth suffix) -- the precise
        // element type and nesting depth are already checked properly,
        // with much better error messages, right after this call returns.
        NodeType::Array | NodeType::Generic | NodeType::Dict => {
            expected_type == "Array" || expected_type.ends_with('*')
        }
        _ => true, // Complex expressions/runtime-evaluated nodes bypass static parser-level checking
    }
}

impl Parser {
    pub fn new(mut tokens: Vec<Token>) -> Self {
        if tokens.last().map(|t| &t.typ) != Some(&TokenType::Eof) {
            tokens.push(Token::new(TokenType::Eof, ""));
        }
        Parser { tokens, idx: 0, var_types: HashMap::new() }
    }

    /// Parse a statement fragment without accepting unmatched closing braces.
    pub(crate) fn parse_statements(&mut self) -> AstNode {
        let mut program = AstNode::new(NodeType::MainDef);
        program.body = self.parse_body();
        self.eat(TokenType::Eof);
        program
    }

    fn cur(&self) -> &Token {
        if self.idx < self.tokens.len() {
            &self.tokens[self.idx]
        } else {
            self.tokens.last().unwrap()
        }
    }

    fn peek(&self, offset: usize) -> &Token {
        let i = self.idx + offset;
        if i < self.tokens.len() { &self.tokens[i] } else { self.tokens.last().unwrap() }
    }

    fn advance(&mut self) { self.idx += 1; }

    fn eat(&mut self, expected: TokenType) {
        if self.cur().typ == expected {
            self.advance();
        } else {
            super::sdk::fail(format!("Syntax Error: expected {:?} but got {:?} ('{}') at index {}",
                expected, self.cur().typ, self.cur().value, self.idx));
        }
    }
    pub fn parse_program(&mut self) -> AstNode {
        self.parse_declarations(true)
    }

    /// Parse imported workspace definitions without an executable entry point.
    pub(crate) fn parse_workspace_library(&mut self) -> AstNode {
        if self.cur().typ == TokenType::Package {
            self.advance();
            self.eat(TokenType::Identifier);
            self.eat(TokenType::Semicolon);
        }
        self.parse_declarations(false)
    }

    fn parse_declarations(&mut self, require_main: bool) -> AstNode {
        let mut prog = AstNode::new(NodeType::MainDef);
        let mut found_main = false;
        loop {
            let cur_typ = self.cur().typ.clone();
            match cur_typ {
                TokenType::Eof => break,
                TokenType::Import => { self.parse_import(); }
                TokenType::Identifier if self.cur().value == "from" => {
                    self.advance();
                    self.advance();
                    self.eat(TokenType::Import);
                    self.eat(TokenType::Multiply);
                    self.eat(TokenType::Semicolon);
                }
                TokenType::Def => {
                    prog.body.push(self.parse_function_definition(false));
                }
                TokenType::Enum => {
                    prog.body.push(self.parse_enum_definition());
                }
                TokenType::Async => {
                    self.advance();
                    let mut f = self.parse_function_definition(false);
                    f.set_is_async(true);
                    prog.body.push(f);
                }
                TokenType::Public if self.peek(1).typ == TokenType::Class
                    && self.peek(2).typ == TokenType::Main =>
                {
                    if !require_main { super::sdk::fail("Import Error: library files cannot declare main".into()); }
                    if found_main {
                        super::sdk::fail(format!("Syntax Error: only one 'public class main(@self){{...}}' is allowed per file"));
                    }
                    found_main = true;
                    self.advance(); // public
                    self.eat(TokenType::Class);
                    self.eat(TokenType::Main);
                    self.eat(TokenType::LParen);
                    self.eat(TokenType::At);
                    self.eat(TokenType::Self_);
                    self.eat(TokenType::RParen);
                    self.eat(TokenType::LBrace);
                    let mut inner = self.parse_body();
                    prog.body.append(&mut inner);
                    self.eat(TokenType::RBrace);
                }
                TokenType::Public => {
                    self.advance();
                    if self.cur().typ != TokenType::Class {
                        super::sdk::fail(format!("Syntax Error: expected 'class' after 'public'"));
                    }
                    prog.body.push(self.parse_class_definition());
                }
                TokenType::Private => {
                    self.advance();
                    if self.cur().typ != TokenType::Class {
                        super::sdk::fail(format!("Syntax Error: expected 'class' after 'private'"));
                    }
                    let mut c = self.parse_class_definition();
                    c.set_is_private(true);
                    prog.body.push(c);
                }
                TokenType::Class => {
                    super::sdk::fail(format!("Syntax Error: class declarations must start with 'public' or 'private', got bare 'class'"));
                }
                _ => {
                    super::sdk::fail(format!(
                        "Syntax Error: expected 'import', a top-level 'func'/'class', or 'public class main(@self){{...}}', got {:?} ('{}')",
                        self.cur().typ, self.cur().value
                    ));
                }
            }
        }
        if require_main && !found_main {
            super::sdk::fail(format!("Syntax Error: no 'public class main(@self){{...}}' entry point found in file"));
        }
        prog
    }

    fn parse_import(&mut self) -> AstNode {
        self.eat(TokenType::Import);
        let dotted = self.cur().typ == TokenType::Identifier;
        let mut pack = self.cur().value.clone();
        if !matches!(self.cur().typ, TokenType::Identifier | TokenType::StringLiteral) {
            super::sdk::fail("Syntax Error: expected package name or quoted import path".into());
        }
        self.advance();
        while dotted && self.cur().typ == TokenType::Dot {
            self.advance();
            pack.push('.');
            pack.push_str(&self.cur().value);
            self.eat(TokenType::Identifier);
        }
        let alias = if self.cur().typ == TokenType::As {
            self.eat(TokenType::As);
            let a = self.cur().value.clone();
            self.eat(TokenType::Identifier);
            Some(a)
        } else {
            None
        };
        self.eat(TokenType::Semicolon);
        let mut n = AstNode::new(NodeType::Import);
        n.str_val = Some(pack);
        n.name = alias;
        n
    }

    pub fn parse_package_file(&mut self) -> AstNode {
        self.eat(TokenType::Package);
        self.advance();
        self.eat(TokenType::Semicolon);
        let mut pkg = AstNode::new(NodeType::MainDef);
        while self.cur().typ != TokenType::Eof {
            match self.cur().typ {
                TokenType::Def => { pkg.body.push(self.parse_function_definition(false)); }
                TokenType::Async => {
                    self.advance();
                    let mut f = self.parse_function_definition(false);
                    f.set_is_async(true);
                    pkg.body.push(f);
                }
                TokenType::Public => {
                    self.advance();
                    if self.cur().typ != TokenType::Class {
                        super::sdk::fail(format!("Package Error: expected 'class' after 'public'"));
                    }
                    pkg.body.push(self.parse_class_definition());
                }
                TokenType::Private => {
                    self.advance();
                    if self.cur().typ != TokenType::Class {
                        super::sdk::fail(format!("Package Error: expected 'class' after 'private'"));
                    }
                    let mut c = self.parse_class_definition();
                    c.set_is_private(true);
                    pkg.body.push(c);
                }
                TokenType::Class => {
                    super::sdk::fail(format!("Package Error: class declarations must start with 'public' or 'private', got bare 'class'"));
                }
                _ => {
                    super::sdk::fail(format!("Package Error: only func/class definitions allowed in package, got '{}'",
                        self.cur().value));
                }
            }
        }
        pkg
    }

    fn parse_body(&mut self) -> Vec<AstNode> {
        let mut stmts = Vec::new();
        while self.cur().typ != TokenType::RBrace && self.cur().typ != TokenType::Eof {
            stmts.push(self.parse_statement());
        }
        stmts
    }
    fn parse_enum_definition(&mut self)->AstNode{
        self.eat(TokenType::Enum);
        let mut n=AstNode::new(NodeType::EnumDef);
        n.name=Some(self.cur().value.clone());
        self.eat(TokenType::Identifier);
        self.eat(TokenType::LBrace);
        // Bugfix: this used to assign the AstNode returned by an
        // EnumBody-wrapping helper straight into `n.body`, but `body` is a
        // `Vec<AstNode>` and the helper returned a single `AstNode` -- a
        // type mismatch that meant the whole file failed to build, so no
        // enum ever actually ran. Variant names are simple identifiers with
        // no sub-expressions, so they're stored directly as `n.params`
        // (a `Vec<String>`) instead of needing a wrapper node at all.
        n.params=self.parse_enum_variants();
        self.eat(TokenType::RBrace);
        n
    }
    fn parse_enum_variants(&mut self)->Vec<String>{
      let mut variants = Vec::new();
      while self.cur().typ!=TokenType::RBrace && self.cur().typ!=TokenType::Eof{
       variants.push(self.cur().value.clone());
       self.eat(TokenType::Identifier);
       // Trailing comma is optional: `enum X { A, B, C }` and
       // `enum X { A, B, C, }` are both valid.
       if self.cur().typ==TokenType::Comma{
           self.advance();
       } else {
           break;
       }
      }
      variants
    }
    fn parse_function_definition(&mut self, is_method: bool) -> AstNode {
        self.eat(TokenType::Def);
        let name = self.cur().value.clone();
        self.eat(TokenType::Identifier);
        self.eat(TokenType::LParen);
        let mut n = AstNode::new(NodeType::FuncDef);
        let mut t: Vec<String> = vec![];
        n.name = Some(name);
        n.set_is_method(is_method);
        if self.cur().typ != TokenType::RParen {
            if self.cur().typ == TokenType::Self_ {
                n.params.push("self".to_string());
                self.advance();
            } else {
                n.params.push(self.cur().value.clone());
                self.eat(TokenType::Identifier);
                self.eat(TokenType::Colon);
                t.push(self.parse_type());
            }
            while self.cur().typ == TokenType::Comma {
                self.advance();
                n.params.push(self.cur().value.clone());
                self.eat(TokenType::Identifier);
                self.eat(TokenType::Colon);
                t.push(self.parse_type());
            }
        }
        self.eat(TokenType::RParen);
        self.eat(TokenType::Arrow);
        let ret_type = self.parse_type();
        self.eat(TokenType::LBrace);
        n.body = self.parse_body();
        self.eat(TokenType::RBrace);
        n.own_type = ret_type;
        n
    }

    fn parse_class_definition(&mut self) -> AstNode {
        self.eat(TokenType::Class);
        let name = self.cur().value.clone();
        self.eat(TokenType::Identifier);
        let mut n = AstNode::new(NodeType::ClassDef);
        n.name = Some(name);
        if self.cur().typ == TokenType::LessThan {
            self.advance();
            loop {
                let param = self.cur().value.clone();
                self.eat(TokenType::Identifier);
                if n.params.contains(&param) {
                    super::sdk::fail(format!("Syntax Error: duplicate type parameter '{param}'"));
                }
                n.params.push(param);
                super::sdk::check_chain(n.params.len());
                if self.cur().typ != TokenType::Comma { break; }
                self.advance();
            }
            self.eat(TokenType::GreaterThan);
        }
        // Generic classes may omit the legacy (@self) header.
        if n.params.is_empty() || self.cur().typ == TokenType::LParen {
            self.eat(TokenType::LParen);
            self.eat(TokenType::At);
            self.eat(TokenType::InnerSelf);
            self.eat(TokenType::RParen);
        }
        self.eat(TokenType::LBrace);
        while self.cur().typ != TokenType::RBrace && self.cur().typ != TokenType::Eof {
            let is_private = match self.cur().typ {
                TokenType::Public => { self.advance(); false }
                TokenType::Private => { self.advance(); true }
                _ => {
                    super::sdk::fail(format!(
                        "Syntax Error: class members must start with 'public' or 'private', got '{}'",
                        self.cur().value
                    ));
                }
            };
            match self.cur().typ {
                TokenType::Let | TokenType::Const | TokenType::Identifier => {
                    let is_const = self.cur().typ == TokenType::Const;
                    if self.cur().typ != TokenType::Identifier { self.advance(); }
                    let fname = self.cur().value.clone();
                    self.eat(TokenType::Identifier);
                    let fval = if self.cur().typ == TokenType::Equal {
                        self.advance();
                        Some(Box::new(self.parse_expression()))
                    } else { None };
                    self.eat(TokenType::Colon);
                    let typ = self.parse_type();
                    self.eat(TokenType::Semicolon);
                    let mut fd = AstNode::new(NodeType::FieldDecl);
                    fd.name = Some(fname);
                    fd.var_type = typ;
                    fd.set_is_const(is_const);
                    fd.set_is_private(is_private);
                    fd.expr = fval;
                    n.fields.push(fd);
                }
                TokenType::Def => {
                    let mut method = self.parse_function_definition(true);
                    method.set_is_private(is_private);
                    if method.name.as_deref() == Some("init") {
                        n.constructor = Some(Box::new(method));
                    } else {
                        n.methods.push(method);
                    }
                }
                TokenType::Async => {
                    self.advance();
                    let mut method = self.parse_function_definition(true);
                    method.set_is_async(true);
                    method.set_is_private(is_private);
                    if method.name.as_deref() == Some("init") {
                        super::sdk::fail(format!("Syntax Error: constructor 'init' cannot be async"));
                    }
                    n.methods.push(method);
                }
                _ => {
                    super::sdk::fail(format!("Syntax Error: unexpected token in class body: '{}'", self.cur().value));
                }
            }
        }
        self.eat(TokenType::RBrace);
        n
    }

    fn parse_primary(&mut self) -> AstNode {
        let _depth = super::sdk::enter_depth();
        let cur_typ = self.cur().typ.clone();
        let cur_val = self.cur().value.clone();

        match cur_typ {
            TokenType::Match => self.parse_match(false),
            TokenType::Number => {
                let mut n = AstNode::new(NodeType::Int);
                n.int_val = cur_val.parse().unwrap_or_else(|_| super::sdk::fail(format!("Integer literal out of range: {cur_val}")));
                self.advance();
                n
            }
            TokenType::FloatLiteral => {
                let mut n = AstNode::new(NodeType::Float);
                n.fval = cur_val.parse().unwrap_or(0.0);
                self.advance();
                n
            }
            TokenType::ImaginaryLiteral => {
                let mut n = AstNode::new(NodeType::Imaginary);
                n.fval = cur_val.parse().unwrap_or(0.0);
                self.advance();
                n
            }
            TokenType::StringLiteral => {
                let mut n = AstNode::new(NodeType::Str);
                n.str_val = Some(cur_val);
                self.advance();
                n
            }
            TokenType::RegexString => {
                let mut n = AstNode::new(NodeType::RegexString);
                n.str_val = Some(cur_val);
                self.advance();
                n
            }
            TokenType::BacktickString => {
                self.advance();
                let s = cur_val;
                let chars: Vec<char> = s.chars().collect();
                let len = chars.len();
                let mut n = AstNode::new(NodeType::TemplateStr);
                let mut i = 0;
                let mut buf = String::new();
                while i <= len {
                    if i < len && chars[i] == '$' && i + 1 < len && chars[i + 1] == '{' {
                        if !buf.is_empty() {
                            let mut lit = AstNode::new(NodeType::Str);
                            lit.str_val = Some(buf.clone());
                            n.template_parts.push(lit);
                            buf.clear();
                        }
                        i += 2;
                        let vstart = i;
                        while i < len && chars[i] != '}' { i += 1; }
                        if i == len {
                            super::sdk::fail("Syntax Error: unterminated template interpolation".into());
                        }
                        let varexpr: String = chars[vstart..i].iter().collect();
                        i += 1;
                        let part_node = if let Some(dot_pos) = varexpr.find('.') {
                            let obj_n = &varexpr[..dot_pos];
                            let mem_n = &varexpr[dot_pos + 1..];
                            let mut obj_node = AstNode::new(NodeType::VarAccess);
                            obj_node.name = Some(obj_n.to_string());
                            let mut ma = AstNode::new(NodeType::MemberAccess);
                            ma.object = Some(Box::new(obj_node));
                            ma.name = Some(mem_n.to_string());
                            ma
                        } else {
                            let mut va = AstNode::new(NodeType::VarAccess);
                            va.name = Some(varexpr);
                            va
                        };
                        n.template_parts.push(part_node);
                    } else if i < len {
                        buf.push(chars[i]);
                        i += 1;
                    } else {
                        if !buf.is_empty() {
                            let mut lit = AstNode::new(NodeType::Str);
                            lit.str_val = Some(buf.clone());
                            n.template_parts.push(lit);
                        }
                        break;
                    }
                }
                n
            }
            TokenType::Range => {
                self.advance();
                self.eat(TokenType::LParen);
                let mut n = AstNode::new(NodeType::FuncCall);
                n.name = Some("range".to_string());
                if self.cur().typ != TokenType::RParen {
                    n.args.push(self.parse_expression());
                    while self.cur().typ == TokenType::Comma {
                        self.advance();
                        n.args.push(self.parse_expression());
                    }
                }
                self.eat(TokenType::RParen);
                n
            }
            TokenType::Readln => {
                self.advance();
                self.eat(TokenType::LParen);
                let prompt = self.parse_expression();
                self.eat(TokenType::RParen);
                let mut n = AstNode::new(NodeType::Readln);
                n.expr = Some(Box::new(prompt));
                n
            }
            TokenType::Readi => {
                self.advance();
                self.eat(TokenType::LParen);
                let prompt = self.parse_expression();
                self.eat(TokenType::RParen);
                let mut n = AstNode::new(NodeType::Readi);
                n.expr = Some(Box::new(prompt));
                n
            }
            TokenType::Readf => {
                self.advance();
                self.eat(TokenType::LParen);
                let prompt = self.parse_expression();
                self.eat(TokenType::RParen);
                let mut n = AstNode::new(NodeType::Readf);
                n.expr = Some(Box::new(prompt));
                n
            }
            TokenType::LBrack => {
                self.advance();
                let mut n = AstNode::new(NodeType::Generic);
                if self.cur().typ != TokenType::RBrack {
                    n.args.push(self.parse_expression());
                    while self.cur().typ == TokenType::Comma {
                        self.advance();
                        if self.cur().typ == TokenType::RBrack { break; }
                        n.args.push(self.parse_expression());
                    }
                }
                self.eat(TokenType::RBrack);
                n
            }
            TokenType::New => {
                self.advance();
                let class_name = self.cur().value.clone();
                self.eat(TokenType::Identifier);
                // `new Color.RED` -- enum constants aren't constructed, so
                // this is just sugar for the plain `Color.RED` member-access
                // form (kept so existing `new Enum.Variant` call sites, and
                // anyone coming from a language where `new` is always
                // required, keep working).
                if self.cur().typ == TokenType::Dot {
                    self.advance();
                    let variant = self.cur().value.clone();
                    self.eat(TokenType::Identifier);
                    let mut obj = AstNode::new(NodeType::VarAccess);
                    obj.name = Some(class_name);
                    let mut ma = AstNode::new(NodeType::MemberAccess);
                    ma.object = Some(Box::new(obj));
                    ma.name = Some(variant);
                    return ma;
                }
                let mut n = AstNode::new(NodeType::ObjectCreation);
                n.name = Some(class_name);
                if self.cur().typ == TokenType::LessThan {
                    n.params = self.parse_type_arguments();
                }
                self.eat(TokenType::LParen);
                if self.cur().typ != TokenType::RParen {
                    n.args.push(self.parse_expression());
                    while self.cur().typ == TokenType::Comma {
                        self.advance();
                        n.args.push(self.parse_expression());
                    }
                }
                self.eat(TokenType::RParen);
                n
            }
            TokenType::LParen => {
                self.advance();
                let e = self.parse_expression();
                self.eat(TokenType::RParen);
                e
            }
            TokenType::Self_ => {
                self.advance();
                let mut node = AstNode::new(NodeType::VarAccess);
                node.name = Some("self".to_string());
                let mut chain = 0;
                while self.cur().typ == TokenType::Dot {
                    chain += 1;
                    super::sdk::check_chain(chain);
                    self.advance();
                    let member = self.cur().value.clone();
                    self.eat(TokenType::Identifier);
                    let mut ma = AstNode::new(NodeType::MemberAccess);
                    ma.object = Some(Box::new(node));
                    ma.name = Some(member);
                    if self.cur().typ == TokenType::LParen {
                        ma.set_is_call(true);
                        self.advance();
                        if self.cur().typ != TokenType::RParen {
                            ma.args.push(self.parse_expression());
                            while self.cur().typ == TokenType::Comma {
                                self.advance();
                                ma.args.push(self.parse_expression());
                            }
                        }
                        self.eat(TokenType::RParen);
                    }
                    node = ma;
                }
                node
            }
            TokenType::Not | TokenType::Minus => {
                self.advance();
                let operand = self.parse_primary();
                let mut n = AstNode::new(NodeType::UnaryOp);
                n.str_val = Some(if cur_typ == TokenType::Not { "not".to_string() } else { "-".to_string() });
                n.left = Some(Box::new(operand));
                n
            }
            TokenType::Await => {
                self.advance();
                let operand = self.parse_primary();
                let mut n = AstNode::new(NodeType::Await);
                n.left = Some(Box::new(operand));
                n
            }
            TokenType::Identifier => {
                let name = cur_val.clone();
                self.advance();
                if self.cur().typ == TokenType::LParen {
                    self.advance();
                    let mut n = AstNode::new(NodeType::FuncCall);
                    n.name = Some(name.clone());
                    if self.cur().typ != TokenType::RParen {
                        n.args.push(self.parse_expression());
                        while self.cur().typ == TokenType::Comma {
                            self.advance();
                            n.args.push(self.parse_expression());
                        }
                    }
                    self.eat(TokenType::RParen);
                    let mut result = n;
                    let mut chain = 0;
                    while self.cur().typ == TokenType::Dot {
                        chain += 1;
                        super::sdk::check_chain(chain);
                        self.advance();
                        let member = self.cur().value.clone();
                        self.eat(TokenType::Identifier);
                        let mut ma = AstNode::new(NodeType::MemberAccess);
                        ma.object = Some(Box::new(result));
                        ma.name = Some(member);
                        if self.cur().typ == TokenType::LParen {
                            ma.set_is_call(true);
                            self.advance();
                            if self.cur().typ != TokenType::RParen {
                                ma.args.push(self.parse_expression());
                                while self.cur().typ == TokenType::Comma {
                                    self.advance();
                                    ma.args.push(self.parse_expression());
                                }
                            }
                            self.eat(TokenType::RParen);
                        }
                        result = ma;
                    }
                    return result;
                }
                if self.cur().typ == TokenType::Dot {
                    let mut obj = AstNode::new(NodeType::VarAccess);
                    obj.name = Some(name);
                    let mut chain = 0;
                    while self.cur().typ == TokenType::Dot {
                        chain += 1;
                        super::sdk::check_chain(chain);
                        self.advance();
                        let member = self.cur().value.clone();
                        self.eat(TokenType::Identifier);
                        let mut ma = AstNode::new(NodeType::MemberAccess);
                        ma.object = Some(Box::new(obj));
                        ma.name = Some(member);
                        if self.cur().typ == TokenType::LParen {
                            ma.set_is_call(true);
                            self.advance();
                            if self.cur().typ != TokenType::RParen {
                                ma.args.push(self.parse_expression());
                                while self.cur().typ == TokenType::Comma {
                                    self.advance();
                                    ma.args.push(self.parse_expression());
                                }
                            }
                            self.eat(TokenType::RParen);
                        }
                        obj = ma;
                    }
                    return obj;
                }
                if self.cur().typ == TokenType::LBrack {
                    let mut arr = AstNode::new(NodeType::VarAccess);
                    arr.name = Some(name);
                    let mut chain = 0;
                    while self.cur().typ == TokenType::LBrack {
                        chain += 1;
                        super::sdk::check_chain(chain);
                        self.advance();
                        let idx = self.parse_expression();
                        self.eat(TokenType::RBrack);
                        let mut n = AstNode::new(NodeType::Index);
                        n.left = Some(Box::new(arr));
                        n.right = Some(Box::new(idx));
                        arr = n;
                    }
                    return arr;
                }
                let mut n = AstNode::new(NodeType::VarAccess);
                n.name = Some(name);
                n
            }
            TokenType::LBrace => {
                self.advance();
                let mut n = AstNode::new(NodeType::Dict);
                while self.cur().typ != TokenType::RBrace && self.cur().typ != TokenType::Eof {
                    let key = self.cur().value.clone();
                    match self.cur().typ {
                        TokenType::Identifier | TokenType::StringLiteral => { self.advance(); }
                        _ => {
                            super::sdk::fail(format!("Syntax Error: dict key must be identifier or string, got '{:?}'", self.cur().typ));
                        }
                    }
                    self.eat(TokenType::Colon);
                    let val = self.parse_expression();
                    let mut key_node = AstNode::new(NodeType::Str);
                    key_node.str_val = Some(key);
                    n.args.push(key_node);
                    n.args.push(val);
                    if self.cur().typ == TokenType::Comma { self.advance(); }
                }
                self.eat(TokenType::RBrace);
                n
            }
            _ => {
                super::sdk::fail(format!("Syntax Error: unexpected token in expression: {:?} ('{}')",
                    cur_typ, cur_val));
            }
        }
    }

    fn parse_factor(&mut self) -> AstNode {
        self.parse_primary()
    }

    fn parse_term(&mut self) -> AstNode {
        let mut left = self.parse_factor();
        let mut chain = 0;
        while matches!(self.cur().typ,
            TokenType::Multiply | TokenType::Divide | TokenType::Modulo)
        {
            chain += 1;
            super::sdk::check_chain(chain);
            let op = self.cur().value.clone();
            self.advance();
            let mut n = AstNode::new(NodeType::BinaryOp);
            n.str_val = Some(op);
            n.left = Some(Box::new(left));
            n.right = Some(Box::new(self.parse_factor()));
            left = n;
        }
        left
    }

    fn parse_additive(&mut self) -> AstNode {
        let mut left = self.parse_term();
        let mut chain = 0;
        while matches!(self.cur().typ, TokenType::Plus | TokenType::Minus) {
            chain += 1;
            super::sdk::check_chain(chain);
            let op = self.cur().value.clone();
            self.advance();
            let mut n = AstNode::new(NodeType::BinaryOp);
            n.str_val = Some(op);
            n.left = Some(Box::new(left));
            n.right = Some(Box::new(self.parse_factor()));
            left = n;
        }
        left
    }

    fn parse_comparison(&mut self) -> AstNode {
        let mut left = self.parse_additive();
        let mut chain = 0;
        while matches!(self.cur().typ,
            TokenType::EqualEqual | TokenType::NotEqual |
            TokenType::LessThan | TokenType::GreaterThan |
            TokenType::LessEqual | TokenType::GreaterEqual |
            TokenType::Caret | TokenType::Line)
        {
            chain += 1;
            super::sdk::check_chain(chain);
            let op = self.cur().value.clone();
            self.advance();
            let mut n = AstNode::new(NodeType::BinaryOp);
            n.str_val = Some(op);
            n.left = Some(Box::new(left));
            n.right = Some(Box::new(self.parse_additive()));
            left = n;
        }
        left
    }

    fn parse_expression(&mut self) -> AstNode {
        let mut left = self.parse_comparison();
        let mut chain = 0;
        while self.cur().typ == TokenType::And || self.cur().typ == TokenType::Or {
            chain += 1;
            super::sdk::check_chain(chain);
            let op = self.cur().value.clone();
            self.advance();
            let mut n = AstNode::new(NodeType::LogicalOp);
            n.str_val = Some(op);
            n.left = Some(Box::new(left));
            n.right = Some(Box::new(self.parse_comparison()));
            left = n;
        }
        left
    }

    fn parse_type_arguments(&mut self) -> Vec<String> {
        let _depth = super::sdk::enter_depth();
        self.eat(TokenType::LessThan);
        let mut args = vec![self.parse_type()];
        while self.cur().typ == TokenType::Comma {
            self.advance();
            args.push(self.parse_type());
            super::sdk::check_chain(args.len());
        }
        // In a declaration like Box<Int>=..., the lexer combines > and =.
        if self.cur().typ == TokenType::GreaterEqual {
            self.tokens[self.idx] = Token::new(TokenType::Equal, "=");
        } else {
            self.eat(TokenType::GreaterThan);
        }
        args
    }

    fn parse_type(&mut self) -> String {
        let token = self.cur();
        let mut name = match token.typ {
            TokenType::Array => "Array".to_owned(),
            TokenType::Float => "Float".to_owned(),
            TokenType::Int => "Int".to_owned(),
            TokenType::Str => "Str".to_owned(),
            TokenType::Null => "Null".to_owned(),
            TokenType::ComplexType => "Complex".to_owned(),
            TokenType::Identifier => {
                if token.value == "Any" {
                    super::sdk::fail("TypeError: Any is not a supported type".into());
                }
                token.value.clone()
            },
            _ => super::sdk::fail(format!("TypeError: {:?} is not a valid type", token.value)),
        };
        let is_null = token.typ == TokenType::Null;
        let is_named = token.typ == TokenType::Identifier;
        self.advance();
        if is_named && self.cur().typ == TokenType::LessThan {
            let args = self.parse_type_arguments();
            name = format!("{name}<{}>", args.join(","));
        }
        while self.cur().typ == TokenType::Multiply {
            if is_null {
                super::sdk::fail("TypeError: Null cannot be a pointer type".into());
            }
            self.advance();
            name.push('*');
        }
        name
    }

    fn parse_var_decl(&mut self) -> AstNode {
        let is_const = self.cur().typ == TokenType::Const;
        self.advance();
        let name = self.cur().value.clone();
        self.eat(TokenType::Identifier);
        self.eat(TokenType::Colon);
        let var_type = self.parse_type();
        self.eat(TokenType::Equal);
        let mut val = self.parse_expression();

        // Infer omitted `new Box(...)` type arguments from the declared target
        // type, e.g. `let box:Box<Int> = new Box(12);`.
        if val.typ == NodeType::ObjectCreation && val.params.is_empty() {
            if let Some((expected_class, arguments)) = split_generic_type(&var_type) {
                if val.name.as_deref() == Some(expected_class.as_str()) {
                    val.params = arguments;
                }
            }
        }

        if !check_node_type(&var_type, &val) {
            super::sdk::fail(format!("TypeError: Variable '{}' declared as '{}' but assigned incompatible expression", name, var_type));
        }

        let declared_depth = var_type.len() - var_type.trim_end_matches('*').len();
        let is_dict_node = val.typ == NodeType::Dict;
        if val.typ == NodeType::Match {
            // The chosen arm is evaluated at runtime, like other dynamic expressions.
        } else if var_type == "Array" && !is_dict_node && matches!(val.typ, NodeType::Array | NodeType::Generic) {
            // plain Array — ok
        } else if var_type == "Array" && !is_dict_node && !matches!(val.typ, NodeType::Array | NodeType::Generic) {
            super::sdk::fail(format!("TypeError: '{}' declared as 'Array' but assigned a non-collection", name));
        } else if !is_dict_node {
            fn list_depth(node: &AstNode) -> usize {
                if !matches!(node.typ, NodeType::Array | NodeType::Generic) { return 0; }
                1 + node.args.iter().map(list_depth).max().unwrap_or(0)
            }
            let actual_depth = list_depth(&val);
            if declared_depth > 0 && actual_depth == 0 {
                super::sdk::fail(format!("TypeError: '{}' declared as pointer type '{}' but assigned a non-list value", name, var_type));
            }
            if declared_depth == 0 && actual_depth > 0 {
                let stars: String = "*".repeat(actual_depth);
                super::sdk::fail(format!("TypeError: '{}' declared as '{}' but assigned a depth-{} list — did you mean '{}{}'?",
                    name, var_type, actual_depth, var_type, stars));
            }
            if declared_depth > 0 && actual_depth > 0 && declared_depth != actual_depth {
                let stars: String = "*".repeat(actual_depth);
                super::sdk::fail(format!("TypeError: '{}' declared as '{}' (depth {}) but list has depth {} — did you mean '{}{}'?",
                    name, var_type, declared_depth, actual_depth,
                    var_type.trim_end_matches('*'), stars));
            }
        }
        self.eat(TokenType::Semicolon);
        self.var_types.insert(name.clone(), var_type.clone());
        let mut n = AstNode::new(NodeType::VarDecl);
        n.name = Some(name);
        n.set_is_const(is_const);
        n.expr = Some(Box::new(val));
        n.var_type = var_type;
        n
    }

    fn parse_assign(&mut self) -> AstNode {
        let node = self.parse_assignment();
        self.eat(TokenType::Semicolon);
        node
    }

    // Shared by ordinary semicolon-terminated statements and comma-separated
    // match arms. The surrounding grammar owns the terminator.
    fn parse_assignment(&mut self) -> AstNode {
        let name = self.cur().value.clone();
        self.eat(TokenType::Identifier);
        self.eat(TokenType::Equal);
        let val = self.parse_expression();

        let expected_type = self.var_types.get(&name).cloned().unwrap_or_default();
        if !expected_type.is_empty() {
            if !check_node_type(&expected_type, &val) {
                super::sdk::fail(format!("TypeError: Cannot assign expression to variable '{}' of type '{}'", name, expected_type));
            }
        }

        let mut n = AstNode::new(NodeType::Assign);
        n.name = Some(name);
        n.var_type = expected_type;
        n.expr = Some(Box::new(val));
        n
    }

    fn parse_print(&mut self) -> AstNode {
        self.eat(TokenType::Print);
        self.eat(TokenType::LParen);
        let e = self.parse_expression();
        self.eat(TokenType::RParen);
        self.eat(TokenType::Semicolon);
        let mut n = AstNode::new(NodeType::Print);
        n.expr = Some(Box::new(e));
        n
    }

    fn parse_perror(&mut self) -> AstNode {
        self.eat(TokenType::Perror);
        self.eat(TokenType::LParen);
        let e = self.parse_expression();
        self.eat(TokenType::RParen);
        self.eat(TokenType::Semicolon);
        let mut n = AstNode::new(NodeType::Perror);
        n.expr = Some(Box::new(e));
        n
    }

    fn parse_return_stmt(&mut self) -> AstNode {
        self.eat(TokenType::Return);
        let e = self.parse_expression();
        self.eat(TokenType::Semicolon);
        let mut n = AstNode::new(NodeType::Return);
        n.expr = Some(Box::new(e));
        n
    }

    // Match patterns deliberately use a small grammar rather than general
    // expressions: a single literal or a qualified enum variant.
    fn parse_match_pattern(&mut self) -> AstNode {
        let negative = self.cur().typ == TokenType::Minus;
        if negative { self.advance(); }
        let token = self.cur().clone();
        match token.typ {
            TokenType::Number => {
                self.advance();
                let mut pattern = AstNode::new(NodeType::Int);
                let text = if negative { format!("-{}", token.value) } else { token.value };
                pattern.int_val = text.parse().unwrap_or_else(|_| super::sdk::fail(format!("Integer match pattern out of range: {text}")));
                pattern
            }
            TokenType::FloatLiteral => {
                self.advance();
                let mut pattern = AstNode::new(NodeType::Float);
                let value: f64 = token.value.parse().unwrap_or_else(|_| super::sdk::fail("Invalid float match pattern".into()));
                pattern.fval = if negative { -value } else { value };
                pattern
            }
            TokenType::StringLiteral if !negative => self.parse_primary(),
            TokenType::Identifier if !negative => {
                self.advance();
                self.eat(TokenType::Dot);
                let variant = self.cur().value.clone();
                self.eat(TokenType::Identifier);
                let mut object = AstNode::new(NodeType::VarAccess);
                object.name = Some(token.value);
                let mut pattern = AstNode::new(NodeType::MemberAccess);
                pattern.object = Some(Box::new(object));
                pattern.name = Some(variant);
                pattern
            }
            _ => super::sdk::fail("Syntax Error: expected a literal, enum variant or '_' in match pattern".into()),
        }
    }

    fn parse_match(&mut self, statement: bool) -> AstNode {
        let _depth = super::sdk::enter_depth();
        self.eat(TokenType::Match);
        let mut node = AstNode::new(NodeType::Match);
        node.expr = Some(Box::new(self.parse_expression()));
        self.eat(TokenType::LBrace);
        let mut exhaustive = false;
        while self.cur().typ != TokenType::RBrace {
            if exhaustive {
                super::sdk::fail("Syntax Error: unconditional '_' match arm must be last".into());
            }
            let mut arm = AstNode::new(NodeType::MatchArm);
            if self.cur().typ == TokenType::Identifier && self.cur().value == "_" {
                self.advance();
            } else {
                arm.args.push(self.parse_match_pattern());
                while self.cur().typ == TokenType::Line {
                    self.advance();
                    arm.args.push(self.parse_match_pattern());
                }
            }
            if self.cur().typ == TokenType::If {
                self.advance();
                arm.left = Some(Box::new(self.parse_expression()));
            }
            exhaustive = arm.args.is_empty() && arm.left.is_none();
            self.eat(TokenType::FatArrow);
            let block = statement && self.cur().typ == TokenType::LBrace;
            if block {
                self.advance();
                // Keep parser-side variable information local to the arm.
                let outer_types = self.var_types.clone();
                arm.body = self.parse_body();
                self.var_types = outer_types;
                self.eat(TokenType::RBrace);
            } else if self.cur().typ == TokenType::Throw {
                arm.expr = Some(Box::new(self.parse_throw_value()));
                if self.cur().typ == TokenType::Semicolon { self.advance(); }
            } else if statement && self.cur().typ == TokenType::Identifier
                && self.peek(1).typ == TokenType::Equal
            {
                arm.body.push(self.parse_assignment());
            } else {
                arm.expr = Some(Box::new(self.parse_expression()));
            }
            node.body.push(arm);
            if self.cur().typ == TokenType::Comma {
                self.advance();
            } else if !block && self.cur().typ != TokenType::RBrace {
                self.eat(TokenType::Comma);
            }
        }
        self.eat(TokenType::RBrace);
        if !exhaustive {
            super::sdk::fail("Syntax Error: match requires a final unconditional '_' arm".into());
        }
        node
    }

    fn parse_if_condition_and_body(&mut self) -> (AstNode, Vec<AstNode>) {
        self.eat(TokenType::LParen);
        let condition = if self.cur().typ == TokenType::Let {
            self.advance();
            let name = self.cur().value.clone();
            self.eat(TokenType::Identifier);
            self.eat(TokenType::Colon);
            let var_type = self.parse_type();
            // Both the Payjar == spelling and Rust-style = are bindings,
            // not equality operators or truthiness checks.
            if self.cur().typ == TokenType::EqualEqual {
                self.advance();
            } else {
                self.eat(TokenType::Equal);
            }
            let mut binding = AstNode::new(NodeType::IfLet);
            binding.name = Some(name);
            binding.var_type = var_type;
            binding.expr = Some(Box::new(self.parse_expression()));
            binding
        } else {
            self.parse_expression()
        };
        self.eat(TokenType::RParen);
        self.eat(TokenType::LBrace);
        let outer_types = if condition.typ == NodeType::IfLet {
            let outer = self.var_types.clone();
            self.var_types.insert(condition.name.clone().unwrap(), condition.var_type.clone());
            Some(outer)
        } else {
            None
        };
        let body = self.parse_body();
        if let Some(outer) = outer_types {
            self.var_types = outer;
        }
        self.eat(TokenType::RBrace);
        (condition, body)
    }

    fn parse_if(&mut self) -> AstNode {
        self.eat(TokenType::If);
        let (cond, then_body) = self.parse_if_condition_and_body();
        let mut n = AstNode::new(NodeType::If);
        n.expr = Some(Box::new(cond));
        n.body = then_body;
        while self.cur().typ == TokenType::Else {
            self.advance();
            if self.cur().typ == TokenType::If {
                self.advance();
                let (ei_cond, ei_body) = self.parse_if_condition_and_body();
                n.else_if_conds.push(ei_cond);
                n.else_if_bodies.push(ei_body);
            } else {
                self.eat(TokenType::LBrace);
                n.else_body = self.parse_body();
                self.eat(TokenType::RBrace);
                break;
            }
        }
        n
    }

    fn parse_while(&mut self) -> AstNode {
        self.eat(TokenType::While);
        self.eat(TokenType::LParen);
        let cond = self.parse_expression();
        self.eat(TokenType::RParen);
        self.eat(TokenType::LBrace);
        let body = self.parse_body();
        self.eat(TokenType::RBrace);
        let mut n = AstNode::new(NodeType::While);
        n.expr = Some(Box::new(cond));
        n.body = body;
        n
    }

    fn parse_for_post(&mut self) -> AstNode {
        if self.cur().typ == TokenType::Identifier {
            let name = self.cur().value.clone();
            self.advance();
            if self.cur().typ == TokenType::PlusPlus {
                self.advance(); self.advance();
                let mut one = AstNode::new(NodeType::Int); one.int_val = 1;
                let mut var = AstNode::new(NodeType::VarAccess); var.name = Some(name.clone());
                let mut add = AstNode::new(NodeType::BinaryOp); add.str_val = Some("+".to_string());
                add.left = Some(Box::new(var)); add.right = Some(Box::new(one));
                let mut n = AstNode::new(NodeType::Assign); n.name = Some(name); n.expr = Some(Box::new(add));
                return n;
            }
            if self.cur().typ == TokenType::MinusMinus {
                self.advance(); self.advance();
                let mut one = AstNode::new(NodeType::Int); one.int_val = 1;
                let mut var = AstNode::new(NodeType::VarAccess); var.name = Some(name.clone());
                let mut sub = AstNode::new(NodeType::BinaryOp); sub.str_val = Some("-".to_string());
                sub.left = Some(Box::new(var)); sub.right = Some(Box::new(one));
                let mut n = AstNode::new(NodeType::Assign); n.name = Some(name); n.expr = Some(Box::new(sub));
                return n;
            }
            if self.cur().typ == TokenType::Equal {
                self.advance();
                let val = self.parse_expression();
                let mut n = AstNode::new(NodeType::Assign); n.name = Some(name); n.expr = Some(Box::new(val));
                return n;
            }
        }
        super::sdk::fail(format!("Syntax Error: invalid for-loop post-step"));
    }

    fn parse_for(&mut self) -> AstNode {
        self.eat(TokenType::For);
        self.eat(TokenType::LParen);
        if !matches!(self.cur().typ, TokenType::Let | TokenType::Const) {
            super::sdk::fail(format!("Syntax Error: for loop expects variable declaration"));
        }
        self.advance();
        let var_name = self.cur().value.clone();
        self.eat(TokenType::Identifier);
        let mut n = AstNode::new(NodeType::For);
        n.name = Some(var_name);
        if self.cur().typ == TokenType::Colon || self.cur().typ == TokenType::In {
            n.set_is_method(true);
            if self.cur().typ == TokenType::Colon {
                self.eat(TokenType::Colon);
                let var_type = self.parse_type();
                n.var_type = var_type;
            }
            self.eat(TokenType::In);
            n.object = Some(Box::new(self.parse_expression()));
            self.eat(TokenType::RParen);
            self.eat(TokenType::LBrace);
            n.body = self.parse_body();
            self.eat(TokenType::RBrace);
        } else {
            n.set_is_method(false);
            self.eat(TokenType::Equal);
            n.left = Some(Box::new(self.parse_expression()));
            self.eat(TokenType::Semicolon);
            n.expr = Some(Box::new(self.parse_expression()));
            self.eat(TokenType::Semicolon);
            n.right = Some(Box::new(self.parse_for_post()));
            self.eat(TokenType::RParen);
            self.eat(TokenType::LBrace);
            n.body = self.parse_body();
            self.eat(TokenType::RBrace);
        }
        n
    }

    /// `try { ... } except (e) { ... }` -- deliberately C-styled (like
    /// C++/Java's `try { } catch (e) { }`) rather than Python's
    /// `try: ... except ... as e:`: braces delimit both blocks and the
    /// caught-exception identifier is parenthesized, consistent with how
    /// every other block construct in this language (if/while/for) looks.
    fn parse_try(&mut self) -> AstNode {
        self.eat(TokenType::Try);
        self.eat(TokenType::LBrace);
        let try_body = self.parse_body();
        self.eat(TokenType::RBrace);
        let mut n = AstNode::new(NodeType::Try);
        n.body = try_body;
        self.eat(TokenType::Except);
        self.eat(TokenType::LParen);
        n.name = Some(self.cur().value.clone());
        self.eat(TokenType::Identifier);
        self.eat(TokenType::RParen);
        self.eat(TokenType::LBrace);
        n.else_body = self.parse_body();
        self.eat(TokenType::RBrace);
        if self.cur().typ == TokenType::Finally {
            self.advance();
            self.eat(TokenType::LBrace);
            n.finally_body = self.parse_body();
            self.eat(TokenType::RBrace);
        }
        n
    }

    fn parse_throw_value(&mut self) -> AstNode {
        self.eat(TokenType::Throw);
        let mut n = AstNode::new(NodeType::Throw);
        n.expr = Some(Box::new(self.parse_expression()));
        n
    }

    fn parse_throw(&mut self) -> AstNode {
        let n = self.parse_throw_value();
        self.eat(TokenType::Semicolon);
        n
    }

    fn parse_statement(&mut self) -> AstNode {
        let _depth = super::sdk::enter_depth();
        let cur_typ = self.cur().typ.clone();
        match cur_typ {
            TokenType::Print => self.parse_print(),
            TokenType::Perror => self.parse_perror(),
            TokenType::Readln | TokenType::Readi | TokenType::Readf => {
                let expr = self.parse_primary();
                self.eat(TokenType::Semicolon);
                expr
            }
            TokenType::Await => {
                let expr = self.parse_expression();
                self.eat(TokenType::Semicolon);
                expr
            }
            TokenType::Let | TokenType::Const => self.parse_var_decl(),
            TokenType::Def => self.parse_function_definition(false),
            TokenType::Async => {
                self.advance();
                let mut f = self.parse_function_definition(false);
                f.set_is_async(true);
                f
            }
            TokenType::Public => {
                self.advance();
                if self.cur().typ == TokenType::Class { return self.parse_class_definition(); }
                super::sdk::fail(format!("Syntax Error: expected 'class' after 'public'"));
            }
            TokenType::Private => {
                self.advance();
                if self.cur().typ == TokenType::Class {
                    let mut c = self.parse_class_definition();
                    c.set_is_private(true);
                    return c;
                }
                super::sdk::fail(format!("Syntax Error: expected 'class' after 'private'"));
            }
            TokenType::Class => {
                super::sdk::fail(format!("Syntax Error: class declarations must start with 'public' or 'private', got bare 'class'"));
            }
            TokenType::If => self.parse_if(),
            TokenType::Match => {
                let node = self.parse_match(true);
                if self.cur().typ == TokenType::Semicolon { self.advance(); }
                node
            }
            TokenType::While => self.parse_while(),
            TokenType::For => self.parse_for(),
            TokenType::Return => self.parse_return_stmt(),
            TokenType::Import => self.parse_import(),
            TokenType::Try => self.parse_try(),
            TokenType::Throw => self.parse_throw(),
            TokenType::Break => {
                self.advance();
                self.eat(TokenType::Semicolon);
                AstNode::new(NodeType::Break)
            }
            TokenType::Continue => {
                self.advance();
                self.eat(TokenType::Semicolon);
                AstNode::new(NodeType::Continue)
            }
            _ => {
                if cur_typ == TokenType::Identifier && self.peek(1).typ == TokenType::LBrack {
                    let obj_name = self.cur().value.clone();
                    self.advance();
                    self.advance();
                    let idx = self.parse_expression();
                    self.eat(TokenType::RBrack);
                    self.eat(TokenType::Equal);
                    let val = self.parse_expression();
                    self.eat(TokenType::Semicolon);
                    let mut obj = AstNode::new(NodeType::VarAccess);
                    obj.name = Some(obj_name);
                    let mut n = AstNode::new(NodeType::IndexAssign);
                    n.object = Some(Box::new(obj));
                    n.left = Some(Box::new(idx));
                    n.expr = Some(Box::new(val));
                    return n;
                }
                if cur_typ == TokenType::Identifier || cur_typ == TokenType::Self_ {
                    let nxt = self.peek(1).typ.clone();
                    if cur_typ == TokenType::Identifier && nxt == TokenType::Equal {
                        return self.parse_assign();
                    }
                    if cur_typ == TokenType::Identifier
                        && (nxt == TokenType::PlusEqual || nxt == TokenType::MinusEqual)
                    {
                        let name = self.cur().value.clone();
                        self.advance();
                        let op = self.cur().value.clone();
                        self.advance();
                        let val = self.parse_expression();
                        self.eat(TokenType::Semicolon);
                        let mut var = AstNode::new(NodeType::VarAccess); var.name = Some(name.clone());
                        let mut bin = AstNode::new(NodeType::BinaryOp);
                        bin.str_val = Some(if op.starts_with('+') { "+".to_string() } else { "-".to_string() });
                        bin.left = Some(Box::new(var)); bin.right = Some(Box::new(val));
                        let mut n = AstNode::new(NodeType::Assign); n.name = Some(name); n.expr = Some(Box::new(bin));
                        return n;
                    }
                    if nxt == TokenType::Dot {
                        let obj_name = self.cur().value.clone();
                        self.advance();
                        let mut obj = AstNode::new(NodeType::VarAccess);
                        obj.name = Some(obj_name);
                        let mut chain = 0;
                        while self.cur().typ == TokenType::Dot {
                            chain += 1;
                            super::sdk::check_chain(chain);
                            self.advance();
                            let member = self.cur().value.clone();
                            self.eat(TokenType::Identifier);
                            if self.cur().typ == TokenType::Equal {
                                self.advance();
                                let val = self.parse_expression();
                                self.eat(TokenType::Semicolon);
                                let mut n = AstNode::new(NodeType::MemberAssign);
                                n.object = Some(Box::new(obj));
                                n.name = Some(member);
                                n.expr = Some(Box::new(val));
                                return n;
                            }
                            let mut ma = AstNode::new(NodeType::MemberAccess);
                            ma.object = Some(Box::new(obj));
                            ma.name = Some(member);
                            if self.cur().typ == TokenType::LParen {
                                ma.set_is_call(true);
                                self.advance();
                                if self.cur().typ != TokenType::RParen {
                                    ma.args.push(self.parse_expression());
                                    while self.cur().typ == TokenType::Comma {
                                        self.advance();
                                        ma.args.push(self.parse_expression());
                                    }
                                }
                                self.eat(TokenType::RParen);
                            }
                            obj = ma;
                        }
                        if obj.typ == NodeType::MemberAccess && obj.is_call() {
                            self.eat(TokenType::Semicolon);
                        }
                        return obj;
                    }
                    if cur_typ == TokenType::Identifier && nxt == TokenType::LParen {
                        let e = self.parse_primary();
                        self.eat(TokenType::Semicolon);
                        return e;
                    }
                }
                super::sdk::fail(format!("Syntax Error: unexpected token '{:?}' ('{}') in statement",
                    self.cur().typ, self.cur().value));
            }
        }
    }
}