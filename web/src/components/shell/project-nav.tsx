import { useQuery } from "@tanstack/react-query";
import { useMatches, useParams } from "@tanstack/react-router";
import { useState } from "react";
import { stageColor } from "../../lib/nav";
import { projectsQuery } from "../../lib/queries";
import { Icon } from "../icon";
import { Bone } from "../skeleton";
import { NavItem } from "./nav-item";

const STORAGE_KEY = "ssp.collapsed-projects";

/** Project ids only; anything else in storage is ignored. */
function readCollapsed(): string[] {
  try {
    const stored: unknown = JSON.parse(localStorage.getItem(STORAGE_KEY) ?? "[]");
    return Array.isArray(stored) ? stored.filter((id) => typeof id === "string") : [];
  } catch {
    return [];
  }
}

/** Each env project as a folder with its stages, or one icon per project in the rail. */
export function ProjectNav({ rail }: { rail: boolean }) {
  const projects = useQuery(projectsQuery);
  const [collapsed, setCollapsed] = useState(readCollapsed);
  const { projectId, stage } = useParams({ strict: false });
  const section = useMatches({ select: (matches) => matches.at(-1)?.staticData.section });
  const current = section === "project" ? projectId : undefined;

  const toggle = (id: string) => {
    const next = collapsed.includes(id)
      ? collapsed.filter((other) => other !== id)
      : [...collapsed, id];
    setCollapsed(next);
    localStorage.setItem(STORAGE_KEY, JSON.stringify(next));
  };

  if (projects.isPending) {
    return (
      <div className="grid gap-4 px-3 py-2.5">
        <Bone className={`h-3 ${rail ? "w-6 justify-self-center" : "w-32"}`} />
        <Bone className={`h-3 ${rail ? "w-6 justify-self-center" : "w-24"}`} />
      </div>
    );
  }
  if (projects.isError) {
    return rail ? null : <p className="px-3 py-1 text-sm text-red">Could not read projects.</p>;
  }

  if (rail) {
    return projects.data.map((project) => (
      <NavItem
        key={project.id}
        rail
        label={project.name}
        icon="folder"
        color="text-blue"
        active={current === project.id}
        link={{ to: "/projects/$projectId", params: { projectId: project.id } }}
      />
    ));
  }

  return projects.data.map((project) => {
    const expanded = !collapsed.includes(project.id);
    // Compare, runs and settings have no stage row, so the project's own row is marked.
    const onProject = current === project.id && (!stage || !expanded);

    return (
      <div key={project.id} className="flex flex-col gap-0.5">
        <button
          type="button"
          aria-expanded={expanded}
          title={project.name}
          onClick={() => toggle(project.id)}
          className={`flex h-nav w-full shrink-0 items-center gap-3 rounded-md px-3 text-left font-semibold -outline-offset-2! transition-colors hover:bg-hover ${onProject ? "bg-selected" : ""}`}
        >
          <Icon name="folder" className="text-blue" />
          <span className="min-w-0 flex-1 truncate">{project.name}</span>
          <Icon
            name={expanded ? "chevron-down" : "chevron-right"}
            size={14}
            className="text-muted"
          />
        </button>
        {expanded &&
          project.stages.map((entry) => (
            <NavItem
              key={entry.name}
              rail={false}
              indent
              label={entry.name}
              icon={entry.protected ? "shield-alert" : "env"}
              color={stageColor(entry)}
              active={current === project.id && stage === entry.name}
              link={{
                to: "/projects/$projectId/stages/$stage",
                params: { projectId: project.id, stage: entry.name },
              }}
            />
          ))}
      </div>
    );
  });
}
