import { Link } from "@tanstack/react-router";
import { useStatus } from "../../lib/agent-state";
import { count } from "../../lib/format";
import { Button, buttonClass } from "../button";
import { Modal } from "../modal";

type ApprovalHostProps = {
  /** True when a request has just arrived. */
  open: boolean;
  onClose: () => void;
};

/** The dialog for requests that arrive while the app is open. A placeholder until the screen is built. */
export function ApprovalHost({ open, onClose }: ApprovalHostProps) {
  const { waiting } = useStatus();

  return (
    <Modal
      open={open}
      onClose={onClose}
      title="Approval needed"
      size="sm"
      footer={
        <>
          <Button data-autofocus onClick={onClose}>
            Later
          </Button>
          <Link to="/approvals" onClick={onClose} className={buttonClass("primary")}>
            Review
          </Link>
        </>
      }
    >
      <p className="text-soft">{count(waiting, "request")} waiting.</p>
    </Modal>
  );
}
