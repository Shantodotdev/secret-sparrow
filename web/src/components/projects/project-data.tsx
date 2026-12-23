import { useQuery } from "@tanstack/react-query";
import type { ReactNode } from "react";
import type { ProjectDetail } from "../../lib/api";
import { projectQuery } from "../../lib/queries";
import { ErrorState } from "../error-state";

type ProjectDataProps = {
  projectId: string;
  /** Shown while the project is read, in the shape of the content. */
  skeleton: ReactNode;
  children: (project: ProjectDetail) => ReactNode;
};

/** Reads a project for one of its tabs. */
export function ProjectData({ projectId, skeleton, children }: ProjectDataProps) {
  const project = useQuery(projectQuery(projectId));

  if (project.data) return children(project.data);
  if (project.isError) {
    return <ErrorState error={project.error} onRetry={() => void project.refetch()} />;
  }

  return skeleton;
}
