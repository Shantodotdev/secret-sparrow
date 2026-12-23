import { api } from "../../lib/api";
import { useShortcut } from "../../lib/shortcut-registry";
import { Button } from "../button";
import { CopyButton } from "../copy-button";
import { Page } from "../page";
import { PageHeader } from "../page-header";
import {
  GeneratedStrength,
  GeneratedValue,
  GeneratorControls,
  useGenerator,
} from "./generator-parts";

export function GeneratorScreen() {
  const generator = useGenerator();
  useShortcut({
    keys: "r",
    label: "New password",
    group: "This screen",
    run: () => void generator.regenerate(),
  });

  return (
    <Page width="readable">
      <PageHeader title="Generator" />
      <div className="flex flex-col gap-4 panel p-4.5">
        <GeneratedValue generator={generator} />
        <div className="flex flex-wrap items-center gap-x-4 gap-y-3">
          <div className="min-w-60 flex-1">
            <GeneratedStrength generator={generator} />
          </div>
          <div className="flex items-center gap-2">
            <CopyButton
              size="md"
              label="Copy password"
              copy={() => api.call("copy_text", { text: generator.made?.value ?? "" })}
            />
            <Button variant="primary" icon="refresh" onClick={() => void generator.regenerate()}>
              New password
            </Button>
          </div>
        </div>
      </div>
      <div className="panel p-4.5">
        <GeneratorControls generator={generator} />
      </div>
    </Page>
  );
}
