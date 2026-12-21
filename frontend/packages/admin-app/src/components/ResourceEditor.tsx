import { json } from "@codemirror/lang-json";
import { ChevronDownIcon } from "@heroicons/react/24/outline";
import { basicSetup } from "codemirror";
import { useAtomValue } from "jotai";
import React, { useEffect, useMemo, useState } from "react";
import { useParams } from "react-router";

import {
  Button,
  DropDownMenu,
  FHIRGenerativeForm,
  JSONResourceEditor,
  Loading,
  MergeViewer,
  Modal,
  Setter,
  Table,
  Tabs,
} from "@haste-health/components";
import {
  Resource,
  ResourceType,
  StructureDefinition,
  id,
} from "@haste-health/fhir-types/r4/types";

import { getClient } from "../db/client";
import { HISTORY_AUTHOR_SELECTOR } from "../utilities";
import { ProjectBundleEntry, getFHIRVersion } from "../db/fhirVersion";

const extensions = [basicSetup, json()];
const HISTORY_PAGE_SIZE = 25;

function ResourceHistory() {
  const client = useAtomValue(getClient);
  const fhirVersion = useAtomValue(getFHIRVersion);
  const { resourceType, id } = useParams();
  const [loading, setLoading] = useState(true);
  const [loadingMore, setLoadingMore] = useState(false);
  const [hasMore, setHasMore] = useState(false);
  const [history, setHistory] = useState<ProjectBundleEntry[]>([]);
  const [diff, setDiff] = useState<
    [ProjectBundleEntry, ProjectBundleEntry] | undefined
  >(undefined);

  const loadHistory = (offset = 0) => {
    if (offset === 0) {
      setLoading(true);
    } else {
      setLoadingMore(true);
    }

    client
      .history_instance(
        {},
        fhirVersion,
        resourceType as ResourceType,
        id as id,
        `_offset=${offset}&_count=${HISTORY_PAGE_SIZE}`,
      )
      .then((response) => {
        setHistory((current) =>
          offset === 0 ? response : [...current, ...response],
        );
        // Assume that if we get full page their are more results.
        setHasMore(response.length === HISTORY_PAGE_SIZE);
      })
      .finally(() => {
        if (offset === 0) {
          setLoading(false);
        } else {
          setLoadingMore(false);
        }
      });
  };

  useEffect(() => {
    loadHistory(0);
  }, [resourceType, id, client]);

  return (
    <Modal
      size="x-large"
      ModalContent={() => (
        <MergeViewer
          extensions={extensions}
          oldValue={JSON.stringify(diff?.[1].resource, null, 2)}
          newValue={JSON.stringify(diff?.[0].resource, null, 2)}
        />
      )}
    >
      {(openModal) => (
        <div>
          <Table
            fhirVersion={fhirVersion}
            isLoading={loading}
            data={history.map((d, i) => ({ ...d, index: i })) ?? []}
            onRowClick={(_row: unknown) => {
              const row = _row as { index: number };
              setDiff([
                history[row.index],
                history[row.index + 1] ?? history[row.index],
              ]);

              openModal(true);
            }}
            columns={[
              {
                id: "resource",
                content: "Resource",
                selector: "$this.resource.type().type",
                selectorType: "fhirpath",
              },
              {
                id: "id",
                content: "ID",
                selector: "$this.resource.id",
                selectorType: "fhirpath",
              },
              {
                id: "interaction",
                content: "Interaction",
                selector: "$this.request.method",
                selectorType: "fhirpath",
              },
              {
                id: "version",
                content: "Version",
                selector: "$this.resource.meta.versionId",
                selectorType: "fhirpath",
              },
              {
                id: "Author",
                content: "Author",
                selector: HISTORY_AUTHOR_SELECTOR,
                selectorType: "fhirpath",
              },
              {
                id: "updated-at",
                content: "Updated at",
                selector: "$this.resource.meta.lastUpdated",
                selectorType: "fhirpath",
              },
            ]}
          />

          {hasMore && (
            <div className="mt-3 flex justify-center">
              <Button
                buttonType="secondary"
                buttonSize="small"
                onClick={() => loadHistory(history.length)}
                disabled={loadingMore}
              >
                {loadingMore ? "Loading..." : "Load more"}
              </Button>
            </div>
          )}
        </div>
      )}
    </Modal>
  );
}

export interface AdditionalContent {
  id: id;
  resourceType: ResourceType;
  resource: Resource | undefined;
  structureDefinition: StructureDefinition | undefined;
  onChange?: React.Dispatch<React.SetStateAction<Resource | undefined>>;
  actions: Parameters<typeof DropDownMenu>[0]["links"];
  leftTabs?: Parameters<typeof Tabs>[0]["tabs"];
  rightTabs?: Parameters<typeof Tabs>[0]["tabs"];
}
export default function ResourceEditorComponent({
  id,
  actions,
  resource,
  structureDefinition,
  onChange,
  leftTabs: leftSide = [],
  rightTabs: rightSide = [],
}: AdditionalContent) {
  const client = useAtomValue(getClient);
  const fhirVersion = useAtomValue(getFHIRVersion);

  /**
   * Applies a change from the generated form, which hands back a function of
   * the current resource. An empty editor starts from the bare resourceType.
   */
  const setValue = useMemo(
    () => (getResource: Setter) => {
      onChange?.((resource) =>
        getResource(
          resource ?? ({ resourceType: structureDefinition?.type } as Resource),
        ),
      );
    },
    [structureDefinition, onChange],
  );

  return (
    <Tabs
      tabs={[
        // First, so a type with a purpose-built editor opens on it rather
        // than on the generic form.
        ...leftSide,
        // Otherwise the generated form leads, showing what the type allows.
        // It is always listed, even while its definition loads: `Tabs` is
        // uncontrolled, so adding a tab in front later would move the
        // selection out from under the reader.
        {
          // Not `form`: Questionnaire contributes a tab of its own, and two
          // tabs sharing a key render both.
          id: "generated-form",
          title: "Form",
          content: structureDefinition ? (
            <FHIRGenerativeForm
              client={client}
              fhirVersion={fhirVersion}
              setValue={setValue}
              structureDefinition={structureDefinition}
              value={resource}
            />
          ) : (
            <div className="flex flex-1 items-center justify-center py-8">
              <Loading />
            </div>
          ),
        },
        {
          id: "json",
          title: "JSON",
          content: (
            <JSONResourceEditor
              resource={resource}
              onChange={(next: Resource) => onChange?.(next)}
            />
          ),
        },
        ...(id !== "new"
          ? [
              {
                id: "history",
                title: "History",
                content: <ResourceHistory />,
              },
            ]
          : []),
        ...rightSide,
      ]}
      rightSide={
        <DropDownMenu links={actions}>
          <Button buttonType="secondary" buttonSize="small" onClick={() => {}}>
            <span className="flex items-center">
              <span>Actions</span> <ChevronDownIcon className="ml-1 w-3 h-3" />
            </span>
          </Button>
        </DropDownMenu>
      }
    />
  );
}
