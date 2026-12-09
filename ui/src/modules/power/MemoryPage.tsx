import { ComingSoon } from '@/pages/ComingSoon';

export function MemoryPage() {
  return (
    <ComingSoon
      title="Free up memory"
      phase={5}
      what="What is using memory right now, with Close and Stop for the things you can safely end. No RAM cleaner: Windows already gives cached memory back when an app needs it."
    />
  );
}
