import { Link } from "@tanstack/react-router";
import { openDialog } from "../../lib/ui-state";
import { buttonClass, Button } from "../button";
import { Icon } from "../icon";
import { Panel } from "../panel";

const STEP = "flex flex-wrap items-center gap-3 border-t border-line py-3.5 first:border-t-0";

/** Shown while the vault holds nothing: the three ways to put something in it. */
export function GettingStarted() {
  return (
    <Panel title="Get started">
      <ul>
        <li className={STEP}>
          <Icon name="env" className="text-green" />
          <span className="min-w-0 flex-1 basis-40">Keep the keys of a project</span>
          <Button size="sm" variant="primary" onClick={() => openDialog("new-project")}>
            Add a project
          </Button>
        </li>
        <li className={STEP}>
          <Icon name="key-round" className="text-blue" />
          <span className="min-w-0 flex-1 basis-40">Save a password</span>
          <Link to="/items" search={{ new: "login" }} className={buttonClass("secondary", "sm")}>
            Add a login
          </Link>
        </li>
        <li className={STEP}>
          <Icon name="download" className="text-purple" />
          <span className="min-w-0 flex-1 basis-40">Bring what you have from another app</span>
          <Link to="/settings/transfer" className={buttonClass("secondary", "sm")}>
            Import
          </Link>
        </li>
      </ul>
    </Panel>
  );
}
