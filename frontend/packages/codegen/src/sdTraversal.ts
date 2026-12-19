/** What a traversal reads of an ElementDefinition, whichever FHIR release it is of. */
type Element = { path: string };

type VisitorFunction<T, E extends Element> = (
  element: E,
  children: T[],
  info: { curIndex: number }
) => T[];

export function eleIndexToChildIndices(
  elements: Array<Element>,
  index?: number
): Array<number> {
  if (index === undefined) {
    return eleIndexToChildIndices(elements, 0);
  } else {
    const parent = elements[index];
    const parentPath = parent.path;
    const depth = (parentPath.match(/\./g) ?? []).length;
    const parentPathEscaped = parentPath.replace(/\./g, "\\."); // Escape periods
    const childRegex = new RegExp("^" + parentPathEscaped + "\\." + "[^\\.]+$");

    let curIndex = index + 1;
    const childrenIndices: number[] = [];
    while (
      curIndex < elements.length &&
      // Conform that the child is a direct child of the parent
      (elements[curIndex]?.path?.match(/\./g) ?? []).length > depth
    ) {
      if (elements[curIndex].path.match(childRegex)) {
        childrenIndices.push(curIndex);
      }
      curIndex++;
    }
    return childrenIndices;
  }
}

function traversalBottomUpSdElements<T, E extends Element>(
  elements: Array<E>,
  index: number,
  visitorFunction: VisitorFunction<T, E>
): T[] {
  const childIndices = eleIndexToChildIndices(elements, index);
  const childTraversalValues: T[] = childIndices.flatMap((childIndex) =>
    traversalBottomUpSdElements(elements, childIndex, visitorFunction)
  );
  return visitorFunction(elements[index], childTraversalValues, {
    curIndex: index,
  });
}

export function traversalBottomUp<T, E extends Element>(
  sd: { snapshot?: { element: Array<E> } },
  visitorFunction: VisitorFunction<T, E>
) {
  const elements = sd.snapshot?.element;
  if (!elements) throw new Error("StructureDefinition has no elements");
  return traversalBottomUpSdElements(elements, 0, visitorFunction);
}
