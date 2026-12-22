import { useEffect, useState } from "react";
import { Segmented } from "@/components/ui/segmented";
import type { StoreModel } from "@/lib/types";
import { useLocal } from "@/stores/local";
import { useMedia } from "@/stores/media";
import { type ModelsTab, useUi } from "@/stores/ui";
import { Downloads } from "./Downloads";
import { InstallDialog } from "./InstallDialog";
import { InstalledModels } from "./Installed";
import { Machine } from "./Machine";
import { MediaStore } from "./MediaStore";
import { Store } from "./Store";

export function ModelsView() {
  const count = useLocal((s) => s.overview?.models.length ?? 0);
  const tab = useUi((s) => s.modelsTab);
  const setTab = (modelsTab: ModelsTab) => useUi.setState({ modelsTab });
  const [open, setOpen] = useState<StoreModel | null>(null);
  useEffect(() => {
    void useLocal.getState().refresh();
    void useLocal.getState().loadPlaces();
    void useMedia.getState().load();
  }, []);
  return (
    <div className="h-full overflow-y-auto">
      <div className="mx-auto w-full max-w-[880px] px-8 pt-9 pb-20">
        <h1 className="text-[26px] leading-8 font-semibold tracking-[-0.015em] text-ink">Models</h1>
        <Machine />
        <Downloads />
        <Segmented
          className="mt-6"
          value={tab}
          onChange={setTab}
          options={[
            { value: "store", label: "Find models" },
            { value: "media", label: "Images and video" },
            { value: "installed", label: count > 0 ? `Installed (${count})` : "Installed" },
          ]}
        />
        {tab === "store" ? (
          <Store onOpen={setOpen} />
        ) : tab === "media" ? (
          <MediaStore />
        ) : (
          <InstalledModels onFind={() => setTab("store")} />
        )}
      </div>
      <InstallDialog model={open} onClose={() => setOpen(null)} />
    </div>
  );
}
