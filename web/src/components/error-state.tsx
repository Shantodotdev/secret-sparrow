import { errorMessage } from "../lib/errors";
import { Button } from "./button";
import { Icon } from "./icon";

type ErrorStateProps = {
  error: unknown;
  onRetry?: () => void;
};

/** Takes the place of content that could not be read. */
export function ErrorState({ error, onRetry }: ErrorStateProps) {
  return (
    <div
      role="alert"
      className="flex h-full min-h-40 flex-col items-center justify-center gap-3 p-6 text-center"
    >
      <span className="grid size-11 place-items-center rounded-full bg-red-tint text-red">
        <Icon name="alert-circle" size={20} />
      </span>
      <p className="max-w-90 font-medium text-soft">{errorMessage(error)}</p>
      {onRetry && (
        <Button size="sm" icon="refresh" onClick={onRetry}>
          Try again
        </Button>
      )}
    </div>
  );
}
