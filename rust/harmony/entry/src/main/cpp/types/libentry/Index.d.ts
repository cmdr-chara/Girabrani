export type Choose = (id: number, folder: boolean, multiple: boolean, extensions: string) => void;
export const configure: (filesDir: string, density: number, dark: boolean, choose: Choose) => void;
export const chosen: (id: number, paths: string) => void;
