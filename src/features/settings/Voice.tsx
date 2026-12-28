import { Button } from "@/components/ui/button";
import { mb, VoiceDownload } from "@/features/composer/Voice";
import { useSpeech } from "@/stores/speech";
import { Group } from "./parts";

export function Voice() {
  const status = useSpeech((s) => s.status);
  return (
    <Group
      title="Voice input"
      hint="Talk instead of typing, with the microphone button in the message box. It runs on this computer and understands English, German and 23 more European languages. Speech model: Parakeet v3 by NVIDIA (CC BY 4.0)."
      action={
        status?.ready ? (
          <Button
            size="xs"
            variant="secondary"
            onClick={() => void useSpeech.getState().remove()}
            aria-label="Remove voice input"
          >
            Remove, frees {mb(status.size)}
          </Button>
        ) : undefined
      }
    >
      <VoiceDownload />
      {status?.ready && <p className="text-ui text-fg-3">Ready to use.</p>}
    </Group>
  );
}
