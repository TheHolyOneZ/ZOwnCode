import type { Answer, Job } from "./codePlugin";
import { colour } from "./highlighter";

Date.now = () => 0;

const page = self as unknown as {
  postMessage: (a: Answer) => void;
  onmessage: ((e: MessageEvent<Job>) => void) | null;
};

page.onmessage = ({ data: { id, ...options } }) => {
  colour(options).then(
    (result) => page.postMessage({ id, result }),
    () => page.postMessage({ id }),
  );
};
