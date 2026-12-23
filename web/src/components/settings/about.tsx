import { useQuery } from "@tanstack/react-query";
import type { AppInfo } from "../../lib/api";
import { appInfoQuery } from "../../lib/queries";
import { visibleText } from "../../lib/untrusted";
import { Logo } from "../logo";
import { Group, Loaded, Path, Row } from "./parts";

/** The limits from docs/SECURITY.md, stated as plainly as there. */
const UNPROTECTED = [
  "Malware running as your user while the vault is unlocked. It can read memory, screen and keyboard.",
  "A program you approved that sends its values elsewhere. Approving a command approves whatever it does later.",
  "Losing both your master password and your recovery kit. The data is gone by design.",
];

function About({ info }: { info: AppInfo }) {
  return (
    <>
      <Group title="Secret Sparrow">
        <Row label="Version" detail={info.version}>
          <Logo size={40} />
        </Row>
        <Row label="Vault file" detail={<Path>{visibleText(info.vault_path)}</Path>} />
        <Row label="License" detail="Apache License 2.0" />
        <Row label="Security audit" detail="It has had no outside security audit." />
      </Group>
      <Group title="What it does not protect against">
        <ul className="list-disc space-y-1.5 pl-4 text-soft marker:text-muted">
          {UNPROTECTED.map((limit) => (
            <li key={limit}>{limit}</li>
          ))}
        </ul>
      </Group>
    </>
  );
}

export function AboutSettings() {
  const info = useQuery(appInfoQuery);

  return (
    <Loaded query={info} skeleton={[4, 3]}>
      {(current) => <About info={current} />}
    </Loaded>
  );
}
