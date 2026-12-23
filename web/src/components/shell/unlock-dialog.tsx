import { useQueryClient } from "@tanstack/react-query";
import { closeUnlockRequest, unlockRequest } from "../../lib/unlock-request";
import { Modal } from "../modal";
import { UnlockForm } from "../unlock-form";

/** Opens when a command needs a fresh unlock. */
export function UnlockDialog() {
  const open = unlockRequest.use();
  const queries = useQueryClient();

  return (
    <Modal open={open} onClose={closeUnlockRequest} title="Unlock" size="sm">
      <UnlockForm
        onUnlocked={() => {
          closeUnlockRequest();
          void queries.invalidateQueries();
        }}
      />
    </Modal>
  );
}
