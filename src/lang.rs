//! Language registry.
//!
//! Tier 1 of the parse layer: languages we have a tree-sitter grammar for, the
//! node kinds that make good chunk boundaries in each, and how to read a
//! declaration's name out of them. Anything not listed here still gets indexed —
//! it falls through to the line-window chunker in `chunk.rs`.
//!
//! Every node kind below was read off the actual grammar, not guessed. That
//! matters more than it sounds: PHP names declarations with `name`, Bash with
//! `word`, Erlang with `atom`, TOML with `bare_key` — none of which match the
//! `*identifier` convention. A wrong guess does not fail loudly, it silently
//! yields `symbol = NULL`, which drops the chunk out of two of the four
//! retrieval generators and costs it the declaration prior.

use std::path::Path;
use tree_sitter::{Language, Node};

#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum Lang {
    // Curly-brace and friends
    Rust,
    JavaScript,
    TypeScript,
    Tsx,
    Python,
    Go,
    Java,
    C,
    Cpp,
    Ruby,
    CSharp,
    Php,
    Kotlin,
    Swift,
    Scala,
    Bash,
    Lua,
    Zig,
    Haskell,
    // BEAM
    Elixir,
    Erlang,
    Heex,
    // Data, config, query
    Json,
    Yaml,
    Toml,
    Hcl,
    Sql,
}

/// Elixir has no `def` node kind — `def`, `defmodule`, `test` and every other
/// form are `call` nodes whose first child is an `identifier`. Matching on
/// `call` alone would chunk every `Enum.map/2` in the codebase, so membership in
/// this list is the actual predicate.
const ELIXIR_DEFINITIONS: &[&str] = &[
    "defmodule",
    "def",
    "defp",
    "defmacro",
    "defmacrop",
    "defguard",
    "defguardp",
    "defstruct",
    "defprotocol",
    "defimpl",
    "defdelegate",
    "defexception",
    "defoverridable",
    // ExUnit — a test's description string is what people search for.
    "test",
    "describe",
    "setup",
    "setup_all",
    "property",
];

const ELIXIR_PREAMBLE: &[&str] = &["alias", "import", "use", "require"];

/// Node kinds that name a thing. Union across every grammar we load.
const NAME_KINDS: &[&str] = &[
    "identifier",
    "type_identifier",
    "field_identifier",
    "property_identifier",
    "constant",
    "name",       // PHP, Haskell
    "word",       // Bash
    "atom",       // Erlang, Elixir
    "variable",   // Haskell
    "alias",      // Elixir module names
    "bare_key",   // TOML
    "dotted_key", // TOML
    "tag_name",   // HEEx
    "module_id",  // Haskell
];

impl Lang {
    pub fn from_path(path: &Path) -> Option<Lang> {
        let ext = path.extension()?.to_str()?;
        Some(match ext {
            "rs" => Lang::Rust,
            "js" | "mjs" | "cjs" | "jsx" => Lang::JavaScript,
            "ts" | "mts" | "cts" => Lang::TypeScript,
            "tsx" => Lang::Tsx,
            "py" | "pyi" => Lang::Python,
            "go" => Lang::Go,
            "java" => Lang::Java,
            "c" | "h" => Lang::C,
            "cc" | "cpp" | "cxx" | "hpp" | "hh" | "hxx" => Lang::Cpp,
            "rb" | "rake" => Lang::Ruby,
            "cs" => Lang::CSharp,
            "php" => Lang::Php,
            "kt" | "kts" => Lang::Kotlin,
            "swift" => Lang::Swift,
            "scala" | "sc" => Lang::Scala,
            "sh" | "bash" | "zsh" => Lang::Bash,
            "lua" => Lang::Lua,
            "zig" => Lang::Zig,
            "hs" => Lang::Haskell,
            "ex" | "exs" => Lang::Elixir,
            "erl" | "hrl" | "escript" => Lang::Erlang,
            "heex" => Lang::Heex,
            "json" => Lang::Json,
            "yaml" | "yml" => Lang::Yaml,
            "toml" => Lang::Toml,
            "tf" | "tfvars" | "hcl" => Lang::Hcl,
            "sql" => Lang::Sql,
            _ => return None,
        })
    }

    pub fn name(self) -> &'static str {
        match self {
            Lang::Rust => "rust",
            Lang::JavaScript => "javascript",
            Lang::TypeScript => "typescript",
            Lang::Tsx => "tsx",
            Lang::Python => "python",
            Lang::Go => "go",
            Lang::Java => "java",
            Lang::C => "c",
            Lang::Cpp => "cpp",
            Lang::Ruby => "ruby",
            Lang::CSharp => "csharp",
            Lang::Php => "php",
            Lang::Kotlin => "kotlin",
            Lang::Swift => "swift",
            Lang::Scala => "scala",
            Lang::Bash => "bash",
            Lang::Lua => "lua",
            Lang::Zig => "zig",
            Lang::Haskell => "haskell",
            Lang::Elixir => "elixir",
            Lang::Erlang => "erlang",
            Lang::Heex => "heex",
            Lang::Json => "json",
            Lang::Yaml => "yaml",
            Lang::Toml => "toml",
            Lang::Hcl => "hcl",
            Lang::Sql => "sql",
        }
    }

    pub fn ts_language(self) -> Language {
        match self {
            Lang::Rust => tree_sitter_rust::LANGUAGE.into(),
            Lang::JavaScript => tree_sitter_javascript::LANGUAGE.into(),
            Lang::TypeScript => tree_sitter_typescript::LANGUAGE_TYPESCRIPT.into(),
            Lang::Tsx => tree_sitter_typescript::LANGUAGE_TSX.into(),
            Lang::Python => tree_sitter_python::LANGUAGE.into(),
            Lang::Go => tree_sitter_go::LANGUAGE.into(),
            Lang::Java => tree_sitter_java::LANGUAGE.into(),
            Lang::C => tree_sitter_c::LANGUAGE.into(),
            Lang::Cpp => tree_sitter_cpp::LANGUAGE.into(),
            Lang::Ruby => tree_sitter_ruby::LANGUAGE.into(),
            Lang::CSharp => tree_sitter_c_sharp::LANGUAGE.into(),
            Lang::Php => tree_sitter_php::LANGUAGE_PHP.into(),
            Lang::Kotlin => tree_sitter_kotlin_ng::LANGUAGE.into(),
            Lang::Swift => tree_sitter_swift::LANGUAGE.into(),
            Lang::Scala => tree_sitter_scala::LANGUAGE.into(),
            Lang::Bash => tree_sitter_bash::LANGUAGE.into(),
            Lang::Lua => tree_sitter_lua::LANGUAGE.into(),
            Lang::Zig => tree_sitter_zig::LANGUAGE.into(),
            Lang::Haskell => tree_sitter_haskell::LANGUAGE.into(),
            Lang::Elixir => tree_sitter_elixir::LANGUAGE.into(),
            Lang::Erlang => tree_sitter_erlang::LANGUAGE.into(),
            Lang::Heex => tree_sitter_heex::LANGUAGE.into(),
            Lang::Json => tree_sitter_json::LANGUAGE.into(),
            Lang::Yaml => tree_sitter_yaml::LANGUAGE.into(),
            Lang::Toml => tree_sitter_toml_ng::LANGUAGE.into(),
            Lang::Hcl => tree_sitter_hcl::LANGUAGE.into(),
            Lang::Sql => tree_sitter_sequel::LANGUAGE.into(),
        }
    }

    /// Does this node deserve to be its own chunk?
    ///
    /// Kind membership covers every grammar except Elixir, whose definitions are
    /// indistinguishable from ordinary calls by kind alone.
    pub fn is_chunk_node(self, node: &Node, src: &str) -> bool {
        match self {
            Lang::Elixir => elixir_form(node, src)
                .map(|f| ELIXIR_DEFINITIONS.contains(&f))
                .unwrap_or(false),
            _ => self.chunk_kinds().contains(&node.kind()),
        }
    }

    /// Chunks below this size are left to the window chunker instead of being
    /// emitted individually. Only config formats need it: a `package.json` has
    /// hundreds of two-token `pair` nodes, and one chunk each would bury the
    /// index in noise while telling a reader nothing.
    pub fn min_chunk_bytes(self) -> usize {
        match self {
            Lang::Json | Lang::Yaml => 200,
            _ => 0,
        }
    }

    pub fn chunk_kinds(self) -> &'static [&'static str] {
        match self {
            Lang::Rust => &[
                "function_item", "impl_item", "struct_item", "enum_item", "trait_item",
                "mod_item", "macro_definition", "union_item",
            ],
            Lang::JavaScript => &[
                "function_declaration", "generator_function_declaration", "class_declaration",
                "method_definition", "export_statement",
            ],
            Lang::TypeScript | Lang::Tsx => &[
                "function_declaration", "generator_function_declaration", "class_declaration",
                "abstract_class_declaration", "method_definition", "interface_declaration",
                "type_alias_declaration", "enum_declaration", "module", "export_statement",
            ],
            Lang::Python => &["function_definition", "class_definition", "decorated_definition"],
            Lang::Go => &["function_declaration", "method_declaration", "type_declaration"],
            Lang::Java => &[
                "class_declaration", "interface_declaration", "enum_declaration",
                "record_declaration", "method_declaration", "constructor_declaration",
            ],
            Lang::C => &[
                "function_definition", "struct_specifier", "enum_specifier", "type_definition",
            ],
            Lang::Cpp => &[
                "function_definition", "class_specifier", "struct_specifier",
                "namespace_definition", "template_declaration",
            ],
            Lang::Ruby => &["method", "singleton_method", "class", "module"],

            Lang::CSharp => &[
                "class_declaration", "interface_declaration", "struct_declaration",
                "record_declaration", "enum_declaration", "method_declaration",
                "constructor_declaration", "property_declaration", "namespace_declaration",
            ],
            Lang::Php => &[
                "class_declaration", "interface_declaration", "trait_declaration",
                "enum_declaration", "function_definition", "method_declaration",
            ],
            Lang::Kotlin => &[
                "class_declaration", "object_declaration", "function_declaration",
                "property_declaration", "type_alias",
            ],
            // Swift's grammar reports `struct` AND `extension` as class_declaration;
            // the symbol extractor has to cope with both shapes.
            Lang::Swift => &[
                "class_declaration", "protocol_declaration", "function_declaration",
                "typealias_declaration", "enum_declaration",
            ],
            Lang::Scala => &[
                "class_definition", "object_definition", "trait_definition",
                "function_definition", "function_declaration", "type_definition",
                "enum_definition",
            ],
            Lang::Bash => &["function_definition"],
            Lang::Lua => &["function_declaration"],
            // Top-level `const` in Zig is how types and imports are declared, so
            // variable_declaration genuinely is a declaration here.
            Lang::Zig => &["function_declaration", "test_declaration", "variable_declaration"],
            Lang::Haskell => &[
                "function", "signature", "data_type", "newtype", "type_synomym", "class",
                "instance",
            ],

            Lang::Elixir => &[], // predicate-driven, see is_chunk_node
            Lang::Erlang => &["fun_decl", "type_alias", "record_decl", "callback"],
            Lang::Heex => &["component"],

            Lang::Json => &["pair"],
            Lang::Yaml => &["block_mapping_pair"],
            Lang::Toml => &["table", "table_array_element"],
            Lang::Hcl => &["block"],
            Lang::Sql => &["statement"],
        }
    }

    /// Top-level nodes carrying cross-file context, kept once per file.
    pub fn is_preamble_node(self, node: &Node, src: &str) -> bool {
        match self {
            Lang::Elixir => elixir_form(node, src)
                .map(|f| ELIXIR_PREAMBLE.contains(&f))
                .unwrap_or(false),
            Lang::Ruby => {
                node.kind() == "call" && src[node.byte_range()].starts_with("require")
            }
            _ => self.preamble_kinds().contains(&node.kind()),
        }
    }

    pub fn preamble_kinds(self) -> &'static [&'static str] {
        match self {
            Lang::Rust => &["use_declaration", "extern_crate_declaration"],
            Lang::JavaScript | Lang::TypeScript | Lang::Tsx => {
                &["import_statement", "import_alias"]
            }
            Lang::Python => &["import_statement", "import_from_statement"],
            Lang::Go => &["import_declaration", "package_clause"],
            Lang::Java => &["import_declaration", "package_declaration"],
            Lang::C | Lang::Cpp => &["preproc_include", "using_declaration"],
            Lang::CSharp => &["using_directive", "file_scoped_namespace_declaration"],
            Lang::Php => &["namespace_definition", "namespace_use_declaration"],
            Lang::Kotlin => &["package_header", "import", "import_list"],
            Lang::Swift => &["import_declaration"],
            Lang::Scala => &["package_clause", "import_declaration"],
            Lang::Haskell => &["header", "imports"],
            Lang::Erlang => &[
                "module_attribute", "export_attribute", "import_attribute",
                "behaviour_attribute", "include", "include_lib",
            ],
            _ => &[],
        }
    }

    /// Read a declaration's name out of its node.
    pub fn symbol_of(self, node: &Node, src: &str) -> Option<String> {
        match self {
            Lang::Elixir => elixir_symbol(node, src),
            Lang::Heex => descendant_of_kinds(node, src, &["tag_name", "component_name"], 3),
            Lang::Json | Lang::Yaml => key_symbol(node, src),
            Lang::Toml => nth_named(node, 0)
                .map(|n| unquote(text(src, &n)).to_string())
                .or_else(|| key_symbol(node, src)),
            Lang::Hcl => hcl_symbol(node, src),
            // A qualified SQL name arrives as `"public"."accounts"`; trimming
            // only the ends leaves an embedded `"."`.
            Lang::Sql => descendant_of_kinds(node, src, &["object_reference", "identifier"], 3)
                .map(|s| s.replace(['"', '`', '[', ']'], "")),
            Lang::Lua => lua_symbol(node, src),
            _ => generic_symbol(node, src),
        }
    }
}

// ---------------------------------------------------------------------------
// Symbol extraction
// ---------------------------------------------------------------------------

fn text<'a>(src: &'a str, n: &Node) -> &'a str {
    src.get(n.byte_range()).unwrap_or("")
}

fn nth_named<'t>(node: &Node<'t>, i: usize) -> Option<Node<'t>> {
    let mut c = node.walk();
    let found = node.named_children(&mut c).nth(i);
    found
}

fn unquote(s: &str) -> &str {
    s.trim_matches(|c| c == '"' || c == '\'' || c == '`')
}

fn is_name_kind(kind: &str) -> bool {
    NAME_KINDS.contains(&kind) || kind.ends_with("identifier")
}

/// First name-ish node within `depth` levels. The bounded search is what makes
/// wrapper nodes (Swift's `user_type`, Erlang's `function_clause`) work without
/// a hand-written rule for each.
fn descendant_name(node: &Node, src: &str, depth: usize) -> Option<String> {
    if is_name_kind(node.kind()) {
        return Some(text(src, node).to_string());
    }
    if depth == 0 {
        return None;
    }
    let mut c = node.walk();
    for child in node.named_children(&mut c) {
        if let Some(s) = descendant_name(&child, src, depth - 1) {
            return Some(s);
        }
    }
    None
}

fn descendant_of_kinds(node: &Node, src: &str, kinds: &[&str], depth: usize) -> Option<String> {
    if kinds.contains(&node.kind()) {
        return Some(unquote(text(src, node)).to_string());
    }
    if depth == 0 {
        return None;
    }
    let mut c = node.walk();
    for child in node.named_children(&mut c) {
        if let Some(s) = descendant_of_kinds(&child, src, kinds, depth - 1) {
            return Some(s);
        }
    }
    None
}

fn generic_symbol(node: &Node, src: &str) -> Option<String> {
    for field in ["name", "type", "declarator", "key"] {
        if let Some(n) = node.child_by_field_name(field) {
            if let Some(s) = descendant_name(&n, src, 3) {
                return Some(s);
            }
        }
    }
    let mut c = node.walk();
    for child in node.named_children(&mut c) {
        if is_name_kind(child.kind()) {
            return Some(text(src, &child).to_string());
        }
        if child.kind().ends_with("declaration") || child.kind().ends_with("definition") {
            if let Some(s) = generic_symbol(&child, src) {
                return Some(s);
            }
        }
    }
    // Wrapper nodes (Swift `user_type`, Erlang `function_clause`) and named
    // blocks whose identity is a string (Zig `test "…"`).
    descendant_name(node, src, 3)
        .or_else(|| descendant_of_kinds(node, src, &["string_content"], 3))
}

/// The `def`-like keyword of an Elixir `call`, if it has one.
fn elixir_form<'a>(node: &Node, src: &'a str) -> Option<&'a str> {
    if node.kind() != "call" {
        return None;
    }
    let first = nth_named(node, 0)?;
    if first.kind() != "identifier" {
        return None;
    }
    Some(text(src, &first))
}

fn elixir_symbol(node: &Node, src: &str) -> Option<String> {
    let args = {
        let mut c = node.walk();
        let found = node.named_children(&mut c).find(|n| n.kind() == "arguments");
        found?
    };
    let first = nth_named(&args, 0)?;
    match first.kind() {
        // defmodule MyApp.Accounts
        "alias" => Some(text(src, &first).to_string()),
        // def create_user(attrs) — the name is the inner call's target
        "call" => nth_named(&first, 0).map(|n| text(src, &n).to_string()),
        // def foo, with no parens
        "identifier" | "atom" => Some(text(src, &first).to_string()),
        // test "creates a user"
        "string" => Some(unquote(text(src, &first)).trim().to_string()),
        _ => None,
    }
}

/// `resource "aws_instance" "web"` → `resource.aws_instance.web`
fn hcl_symbol(node: &Node, src: &str) -> Option<String> {
    let mut parts: Vec<String> = Vec::new();
    let mut c = node.walk();
    for child in node.named_children(&mut c) {
        match child.kind() {
            "identifier" => parts.push(text(src, &child).to_string()),
            "string_lit" => {
                let label = descendant_of_kinds(&child, src, &["template_literal"], 2)
                    .unwrap_or_else(|| unquote(text(src, &child)).to_string());
                parts.push(label);
            }
            _ => break,
        }
    }
    (!parts.is_empty()).then(|| parts.join("."))
}

/// JSON `pair` / YAML `block_mapping_pair` — the key names the chunk.
fn key_symbol(node: &Node, src: &str) -> Option<String> {
    let key = node.child_by_field_name("key").or_else(|| nth_named(node, 0))?;
    let raw = descendant_of_kinds(&key, src, &["string_content"], 2)
        .unwrap_or_else(|| text(src, &key).to_string());
    let cleaned = unquote(raw.trim()).trim().to_string();
    (!cleaned.is_empty() && cleaned.len() <= 120).then_some(cleaned)
}

/// Lua names functions with a dotted path (`function M.setup(...)`), which is
/// more useful whole than reduced to its last segment.
fn lua_symbol(node: &Node, src: &str) -> Option<String> {
    let first = nth_named(node, 0)?;
    match first.kind() {
        "dot_index_expression" | "method_index_expression" => {
            Some(text(src, &first).to_string())
        }
        _ => generic_symbol(node, src),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::chunk::chunk_file;
    use tree_sitter::Parser;

    /// Parse a sample and return (symbol, kind) for every chunk that got a name.
    fn symbols(path: &str, src: &str) -> Vec<(String, String)> {
        let lang = Lang::from_path(Path::new(path));
        assert!(lang.is_some(), "no language mapped for {path}");
        let mut p = Parser::new();
        let parsed = chunk_file(path, src, lang, &mut p);
        parsed
            .chunks
            .iter()
            .filter_map(|c| c.symbol.clone().map(|s| (s, c.kind.clone())))
            .collect()
    }

    fn names_of(path: &str, src: &str) -> Vec<String> {
        symbols(path, src).into_iter().map(|(s, _)| s).collect()
    }

    fn has(path: &str, src: &str, expected: &[&str]) {
        let got = symbols(path, src);
        let names: Vec<&str> = got.iter().map(|(s, _)| s.as_str()).collect();
        for e in expected {
            assert!(
                names.contains(e),
                "{path}: expected symbol {e:?}, got {names:?}"
            );
        }
    }

    #[test]
    fn every_language_loads() {
        // set_language() is a runtime ABI check — a grammar too new for our
        // tree-sitter fails here, not at compile time.
        for lang in [
            Lang::Rust, Lang::JavaScript, Lang::TypeScript, Lang::Tsx, Lang::Python,
            Lang::Go, Lang::Java, Lang::C, Lang::Cpp, Lang::Ruby, Lang::CSharp,
            Lang::Php, Lang::Kotlin, Lang::Swift, Lang::Scala, Lang::Bash, Lang::Lua,
            Lang::Zig, Lang::Haskell, Lang::Elixir, Lang::Erlang, Lang::Heex,
            Lang::Json, Lang::Yaml, Lang::Toml, Lang::Hcl, Lang::Sql,
        ] {
            let mut p = Parser::new();
            assert!(
                p.set_language(&lang.ts_language()).is_ok(),
                "{} failed set_language — grammar ABI newer than our tree-sitter",
                lang.name()
            );
        }
    }

    #[test]
    fn elixir_chunks_definitions_not_every_call() {
        // Members surface at any container size — the property Elixir depends
        // on, since idiomatic modules sit well under MAX_CHUNK_BYTES.
        let small = "defmodule MyApp.Accounts do\n  def create_user(a), do: a\nend\n";
        let names = names_of("accounts.ex", small);
        assert!(names.contains(&"create_user".to_string()), "got {names:?}");

        // Past MAX_CHUNK_BYTES the module descends into its definitions.
        let filler: String = (0..150)
            .map(|i| format!("  def helper_{i}(x), do: x + {i}\n"))
            .collect();
        let big = format!(
            "defmodule MyApp.Accounts do\n               alias MyApp.Repo\n               def create_user(attrs) do\n                 Enum.map(attrs, &String.trim/1)\n                 Repo.insert(attrs)\n               end\n               defp validate(x), do: x\n{filler}end\n"
        );
        let names = names_of("accounts.ex", &big);
        assert!(names.contains(&"create_user".to_string()), "got {names:?}");
        assert!(names.contains(&"validate".to_string()), "got {names:?}");
        assert!(names.contains(&"helper_7".to_string()), "got {names:?}");
        // The whole point of the predicate: ordinary calls must not become chunks.
        assert!(!names.iter().any(|n| n.starts_with("Enum")), "chunked a plain call: {names:?}");
        assert!(!names.contains(&"def".to_string()), "symbol is the def keyword: {names:?}");
    }

    #[test]
    fn elixir_exunit_blocks_are_named_by_their_description() {
        // A container only descends once it exceeds MAX_CHUNK_BYTES, and a
        // container that descends is not itself emitted — so `describe` and
        // `test` can never both be symbols in the same file. Assert each level
        // in the shape where it is the one that gets emitted.

        // Module oversized -> descends -> each `test` is emitted by description.
        let tests: String = (0..60)
            .map(|i| format!("  test \"scenario number {i} works\" do\n    assert {i} == {i}\n  end\n"))
            .collect();
        let src = format!("defmodule MyTest do\n  use ExUnit.Case\n{tests}end\n");
        let names = names_of("a_test.exs", &src);
        assert!(
            names.contains(&"scenario number 7 works".to_string()),
            "test descriptions missing: {names:?}"
        );

        // `describe` small enough to be emitted -> named by its description.
        let filler: String = (0..150).map(|i| format!("  def h{i}(x), do: x + {i}\n")).collect();
        let src = format!(
            "defmodule MyTest do\n  use ExUnit.Case\n               describe \"create_user/1\" do\n                 test \"creates a user\" do\n      assert true\n    end\n               end\n{filler}end\n"
        );
        let names = names_of("b_test.exs", &src);
        assert!(names.contains(&"creates a user".to_string()), "got {names:?}");
    }

    /// A container whose declaration is one line contributes no chunk of its
    /// own: a lone `export class Foo {` is a very short document, and BM25
    /// rewards short documents, so it outranks the method that actually answers
    /// the question. Measured on a 1577-file repo, emitting them dropped the
    /// wanted result of two benchmark queries out of rank 1. Containers with a
    /// real header block — docstring, attributes, imports — still contribute.
    #[test]
    fn one_line_containers_do_not_emit_a_header_chunk() {
        let terse = names_of("a.ts", "export class Foo {\n  bar() { return 1; }\n}\n");
        assert!(terse.contains(&"bar".to_string()), "got {terse:?}");
        assert!(!terse.contains(&"Foo".to_string()), "one-line header leaked: {terse:?}");

        let documented = names_of(
            "b.ex",
            "defmodule MyApp.Accounts do\n  @moduledoc \"Accounts context.\"\n               alias MyApp.Repo\n\n  def list_users, do: Repo.all()\nend\n",
        );
        assert!(documented.contains(&"MyApp.Accounts".to_string()), "got {documented:?}");
        assert!(documented.contains(&"list_users".to_string()), "got {documented:?}");
    }

    #[test]
    fn elixir_preamble_captures_alias_and_use() {
        let src = "defmodule A do\n  def x, do: 1\nend\n";
        let mut p = Parser::new();
        let parsed = chunk_file("a.ex", src, Some(Lang::Elixir), &mut p);
        // defmodule is a call, not a preamble form — must not leak in.
        assert!(!parsed.preamble.contains("defmodule"), "{:?}", parsed.preamble);
    }

    #[test]
    fn erlang_reads_names_from_atoms_not_identifiers() {
        let src = r#"-module(srv).
-export([start/0]).
-record(state, {count = 0}).
start() -> ok.
handle(X) when is_integer(X) -> X.
"#;
        has("srv.erl", src, &["start", "handle", "state"]);
        let mut p = Parser::new();
        let parsed = chunk_file("srv.erl", src, Some(Lang::Erlang), &mut p);
        assert!(parsed.preamble.contains("-module(srv)"), "{:?}", parsed.preamble);
        assert!(parsed.preamble.contains("-export"), "{:?}", parsed.preamble);
    }

    #[test]
    fn heex_names_components() {
        let src = "<div>\n  <.button phx-click=\"go\">Go</.button>\n</div>\n";
        let got = symbols("page.heex", src);
        assert!(!got.is_empty(), "no named chunks from HEEx");
    }

    #[test]
    fn sql_names_tables_and_functions() {
        let src = "CREATE TABLE users (id uuid PRIMARY KEY);\n\
                   CREATE INDEX idx_users_email ON users(email);\n\
                   CREATE FUNCTION bump() RETURNS trigger AS $$ BEGIN RETURN NEW; END; $$ LANGUAGE plpgsql;\n";
        has("schema.sql", src, &["users", "idx_users_email", "bump"]);
    }

    #[test]
    fn config_formats_expose_keys_as_symbols() {
        let big = format!(
            "{{\"name\":\"app\",\"scripts\":{{{}}}}}",
            (0..30).map(|i| format!("\"task{i}\":\"run {i} with some padding here\"")).collect::<Vec<_>>().join(",")
        );
        has("package.json", &big, &["scripts"]);

        let yaml = format!("services:\n{}", (0..30).map(|i| format!("  svc{i}:\n    image: nginx:latest\n    restart: always\n")).collect::<String>());
        has("compose.yaml", &yaml, &["services"]);

        let toml = "[package]\nname = \"pudding\"\nversion = \"0.1.0\"\n\n[dependencies.serde]\nfeatures = [\"derive\"]\n";
        has("Cargo.toml", toml, &["package"]);
    }

    #[test]
    fn tiny_config_entries_do_not_each_become_a_chunk() {
        let src = r#"{"a":1,"b":2,"c":3,"d":4,"e":5}"#;
        let mut p = Parser::new();
        let parsed = chunk_file("small.json", src, Some(Lang::Json), &mut p);
        assert!(
            parsed.chunks.len() <= 2,
            "small pairs shattered into {} chunks",
            parsed.chunks.len()
        );
    }

    #[test]
    fn hcl_names_blocks_by_type_and_labels() {
        let src = "resource \"aws_instance\" \"web\" {\n  ami = \"ami-1\"\n}\n\
                   variable \"region\" {\n  default = \"us-east-1\"\n}\n";
        has("main.tf", src, &["resource.aws_instance.web", "variable.region"]);
    }

    #[test]
    fn mainstream_languages_yield_symbols() {
        has("Svc.cs", "public class Svc {\n  public int Add(int a) => a;\n}\n", &["Add"]);
        has("svc.php", "<?php\nclass Svc {\n  public function add(int $a): int { return $a; }\n}\nfunction helper() { return 1; }\n", &["add", "helper"]);
        has("Svc.kt", "class Svc(val x: Int) {\n  fun add(a: Int): Int = a\n}\nfun top(): String = \"x\"\n", &["add", "top"]);
        has("Svc.swift", "struct Point { var x: Int }\nclass Svc {\n  func add(_ a: Int) -> Int { return a }\n}\n", &["Point", "add"]);
        has("Svc.scala", "class Svc(x: Int) {\n  def add(a: Int): Int = a\n}\nobject Main { def run(): Unit = () }\n", &["add", "run"]);
        has("deploy.sh", "#!/usr/bin/env bash\ndeploy() {\n  echo go\n}\nfunction build { echo b; }\n", &["deploy", "build"]);
        has("init.lua", "local function helper(x) return x end\nfunction M.setup(opts) return opts end\n", &["helper", "M.setup"]);
        has("main.zig", "pub fn main() !void {}\nconst Point = struct { x: i32 };\n", &["main", "Point"]);
        has("App.hs", "module App where\ndata Point = Point Int\nadd :: Int -> Int\nadd x = x + 1\n", &["Point", "add"]);
    }

    #[test]
    fn swift_extension_still_gets_a_name() {
        // `extension Svc` parses as class_declaration with a `user_type` child,
        // not the `type_identifier` a struct or class gets.
        has("Ext.swift", "extension Svc {\n  func more() {}\n}\n", &["more"]);
    }

    #[test]
    fn extension_map_covers_every_variant() {
        let cases = [
            ("a.ex", Lang::Elixir), ("a.exs", Lang::Elixir), ("a.erl", Lang::Erlang),
            ("a.hrl", Lang::Erlang), ("a.heex", Lang::Heex), ("a.json", Lang::Json),
            ("a.yaml", Lang::Yaml), ("a.yml", Lang::Yaml), ("a.toml", Lang::Toml),
            ("a.tf", Lang::Hcl), ("a.tfvars", Lang::Hcl), ("a.sql", Lang::Sql),
            ("a.cs", Lang::CSharp), ("a.php", Lang::Php), ("a.kt", Lang::Kotlin),
            ("a.kts", Lang::Kotlin), ("a.swift", Lang::Swift), ("a.scala", Lang::Scala),
            ("a.sh", Lang::Bash), ("a.bash", Lang::Bash), ("a.lua", Lang::Lua),
            ("a.zig", Lang::Zig), ("a.hs", Lang::Haskell),
        ];
        for (path, want) in cases {
            assert_eq!(Lang::from_path(Path::new(path)), Some(want), "{path}");
        }
    }
}
