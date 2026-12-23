import { createContext, use } from "react";

/** The dialogs of a project, which every one of its tabs can open. */
export type ProjectActions = {
  /** Opens "Add key", for a stage and optionally with a name filled in. */
  addKey: (stage?: string, name?: string) => void;
  importInto: (stage?: string) => void;
};

export const ProjectActionsContext = createContext<ProjectActions | null>(null);

export function useProjectActions(): ProjectActions {
  const actions = use(ProjectActionsContext);
  if (!actions) throw new Error("Project actions are only available inside a project.");

  return actions;
}
