import {
  LRLanguage,
  delimitedIndent,
  foldInside,
  foldNodeProp,
  indentNodeProp,
} from "@codemirror/language";
import { styleTags, tags as t } from "@lezer/highlight";

import { parser } from "./syntax.grammar.js";

/** The FHIRPath language: the parser, highlighting, indentation and folding. */
export const fhirpathLanguage = LRLanguage.define({
  name: "fhirpath",
  parser: parser.configure({
    props: [
      indentNodeProp.add({
        ArgList: delimitedIndent({ closing: ")", align: false }),
        ParenthesizedExpression: delimitedIndent({
          closing: ")",
          align: false,
        }),
      }),
      foldNodeProp.add({
        ArgList: foldInside,
        ParenthesizedExpression: foldInside,
        BlockComment: (node) => ({ from: node.from + 2, to: node.to - 2 }),
      }),
      styleTags({
        "Identifier PropertyName": t.propertyName,
        FunctionName: t.function(t.propertyName),
        ExternalConstant: t.special(t.variableName),
        SpecialVariable: t.self,
        TypeSpecifier: t.typeName,
        String: t.string,
        "Quantity/String CalendarUnit": t.unit,
        Number: t.number,
        Boolean: t.bool,
        DateTime: t.literal,
        Null: t.null,
        "and or xor implies is as in contains div mod": t.operatorKeyword,
        ArithOp: t.arithmeticOperator,
        "CompareOp EqualityOp": t.compareOperator,
        UnionOp: t.operator,
        LineComment: t.lineComment,
        BlockComment: t.blockComment,
        ".": t.derefOperator,
        ",": t.separator,
        "( )": t.paren,
        "[ ]": t.squareBracket,
        "{ }": t.brace,
      }),
    ],
  }),
  languageData: {
    commentTokens: { line: "//", block: { open: "/*", close: "*/" } },
    closeBrackets: { brackets: ["(", "[", "{", "'", "`"] },
    wordChars: "_",
  },
});
