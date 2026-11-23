export type PhotoStatus = "pending" | "keep" | "reject";
export type FilterKey = "all" | "pending" | "keep" | "reject";

export interface Photo {
  id: number;
  src: string;
  name: string;
  meta: string;
  status: PhotoStatus;
  stars: number;
}

export interface Snapshot {
  id: number;
  status: PhotoStatus;
  stars: number;
}
