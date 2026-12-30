import { Browser } from "../page/Browser";

export const Preview = ({ path, root }: { path: string; root: string | null }) => (
  <Browser path={path} root={root} />
);
