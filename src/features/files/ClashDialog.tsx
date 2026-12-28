import { Button } from "@/components/ui/button";
import { Dialog, DialogContent, DialogDescription, DialogTitle } from "@/components/ui/dialog";
import { nameOf } from "@/lib/paths";
import type { Clash } from "@/lib/types";
import { placeIn, useCarry } from "./carry";

export function ClashDialog() {
  const clash = useCarry((s) => s.clash);
  const close = () => useCarry.setState({ clash: null });
  const go = (how: Clash) => {
    close();
    if (clash) void placeIn(clash, how);
  };
  const one = clash?.paths.length === 1;
  return (
    <Dialog open={!!clash} onOpenChange={(open) => !open && close()}>
      <DialogContent className="w-[420px] p-5">
        <DialogTitle className="text-chat font-medium text-fg">
          {clash &&
            (one
              ? `${nameOf(clash.paths[0])} is already in ${nameOf(clash.folder)}`
              : `${clash.paths.length} of these are already in ${nameOf(clash.folder)}`)}
        </DialogTitle>
        <DialogDescription className="mt-1.5 text-ui text-fg-3">
          Replacing moves the old {one ? "one" : "ones"} to the trash.
        </DialogDescription>
        <div className="mt-5 flex justify-end gap-1.5">
          <Button size="sm" onClick={close}>
            Cancel
          </Button>
          <Button size="sm" variant="secondary" onClick={() => go("replace")}>
            Replace
          </Button>
          <Button size="sm" variant="primary" onClick={() => go("keep_both")}>
            Keep both
          </Button>
        </div>
      </DialogContent>
    </Dialog>
  );
}
