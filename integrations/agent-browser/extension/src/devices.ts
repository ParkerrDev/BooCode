// Devices to emulate by name. Pure.

export interface Device {
  readonly width: number;
  readonly height: number;
  readonly dpr: number;
  readonly mobile: boolean;
  readonly userAgent: string;
}

const IOS = "Mozilla/5.0 (iPhone; CPU iPhone OS 18_0 like Mac OS X) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/18.0 Mobile/15E148 Safari/604.1";
const IPAD = "Mozilla/5.0 (iPad; CPU OS 18_0 like Mac OS X) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/18.0 Mobile/15E148 Safari/604.1";
const ANDROID = "Mozilla/5.0 (Linux; Android 15; Pixel 9) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/140.0.0.0 Mobile Safari/537.36";

export const DEVICES: Readonly<Record<string, Device>> = {
  "iphone-16": { width: 393, height: 852, dpr: 3, mobile: true, userAgent: IOS },
  "iphone-se": { width: 375, height: 667, dpr: 2, mobile: true, userAgent: IOS },
  "pixel-9": { width: 412, height: 915, dpr: 2.625, mobile: true, userAgent: ANDROID },
  "ipad": { width: 820, height: 1180, dpr: 2, mobile: true, userAgent: IPAD },
  "laptop": { width: 1440, height: 900, dpr: 1, mobile: false, userAgent: "" },
  "desktop": { width: 1920, height: 1080, dpr: 1, mobile: false, userAgent: "" },
};

export function deviceNames(): string[] {
  return Object.keys(DEVICES);
}
