export interface SelectiveRelay {
  countryCode: string;
  cityCode: string;
  hostname: string;
}

export interface SelectiveSettings {
  preferredRelays: SelectiveRelay[];
  rotationIntervalSeconds: number;
}
