/**
 * Hover tooltips: a function's signature and what it does, an element's or a
 * variable's type and description, and what `$this` is at that point.
 */
import { syntaxTree } from "@codemirror/language";
import { Extension } from "@codemirror/state";
import { EditorView, hoverTooltip } from "@codemirror/view";

import { signature } from "./functions.js";
import {
  InferContext,
  focusAt,
  identifierName,
  lookupVariable,
  membersOf,
  textOf,
  typeOf,
  variableName,
} from "./infer.js";
import {
  FHIRPathMember,
  getScope,
  membersLabel,
  typeLabel,
  valuesLabel,
} from "./scope.js";
import { valuesTheme } from "./theme.js";

function render(heading: string, body?: string, values?: string): HTMLElement {
  const dom = document.createElement("div");
  dom.className = "cm-fhirpath-hover";
  const code = document.createElement("code");
  code.className = "cm-fhirpath-hover-heading";
  code.textContent = heading;
  dom.appendChild(code);
  if (body) {
    const text = document.createElement("div");
    text.className = "cm-fhirpath-hover-body";
    text.textContent = body;
    dom.appendChild(text);
  }
  if (values) {
    const list = document.createElement("code");
    list.className = "cm-fhirpath-values";
    list.textContent = values;
    dom.appendChild(list);
  }
  return dom;
}

function describeMember(
  name: string,
  member: FHIRPathMember | undefined,
): HTMLElement | null {
  if (!member) return null;
  const type = member.detail ?? typeLabel(member.type);
  // Why it cannot be read here is the diagnostic's to say, beside this.
  return render(
    type ? `${name}: ${type}${member.many ? "[]" : ""}` : name,
    member.documentation,
    valuesLabel(member.values) || membersLabel(member.type),
  );
}

const hover = hoverTooltip(async (view, pos, side) => {
  const node = syntaxTree(view.state).resolveInner(pos, side);
  const cx: InferContext = { state: view.state, scope: getScope(view.state) };
  let dom: HTMLElement | null = null;

  switch (node.name) {
    case "FunctionName": {
      const fn = cx.scope.functionsByName.get(
        identifierName(textOf(view.state, node)),
      );
      if (fn) dom = render(signature(fn), fn.documentation);
      break;
    }
    case "PropertyName": {
      const member = node.parent;
      const receiver = member?.firstChild;
      if (member?.name !== "MemberExpression" || !receiver) break;
      const receiverType = await typeOf(
        cx,
        receiver,
        await focusAt(cx, member),
      );
      const name = identifierName(textOf(view.state, node));
      dom = describeMember(
        name,
        (await membersOf(cx, receiverType))?.get(name),
      );
      break;
    }
    case "Identifier": {
      const name = identifierName(textOf(view.state, node));
      const focus = await focusAt(cx, node);
      const member = (await membersOf(cx, focus))?.get(name);
      if (member) dom = describeMember(name, member);
      else {
        const type = await typeOf(cx, node, focus);
        if (type) dom = render(`${name}: ${typeLabel(type)}`);
      }
      break;
    }
    case "ExternalConstant": {
      const text = textOf(view.state, node);
      dom = describeMember(text, lookupVariable(cx.scope, variableName(text)));
      break;
    }
    case "SpecialVariable": {
      const text = textOf(view.state, node);
      if (text === "$this") {
        const focus = await focusAt(cx, node);
        dom = render(
          `$this: ${typeLabel(focus) || "unknown"}`,
          "The item being evaluated.",
        );
      } else if (text === "$index") {
        dom = render(
          "$index: Integer",
          "The position of the item being evaluated.",
        );
      }
      break;
    }
  }

  if (!dom) return null;
  const content = dom;
  return {
    pos: node.from,
    end: node.to,
    above: true,
    create: () => ({ dom: content }),
  };
});

const hoverTheme = EditorView.baseTheme({
  ".cm-fhirpath-hover": {
    padding: "0.25rem 0.5rem",
    maxWidth: "28rem",
    fontSize: "0.8125rem",
  },
  ".cm-fhirpath-hover-heading": {
    fontFamily:
      "ui-monospace, SFMono-Regular, Menlo, Monaco, Consolas, monospace",
  },
  ".cm-fhirpath-hover-body": { marginTop: "0.25rem", whiteSpace: "normal" },
});

/** Hover tooltips for FHIRPath. One instance, shared by every language support. */
export const fhirpathHover: Extension = [hover, hoverTheme, valuesTheme];
