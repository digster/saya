// The types of ios.js (`@saya/tools/ios`): a saya project's iOS app in the simulator.

export interface Command {
  readonly command: string;
  readonly args: string[];
  readonly env?: Readonly<Record<string, string>>;
}

export interface Simulator {
  readonly udid: string;
  readonly name: string;
  readonly runtime: string;
  readonly booted: boolean;
}
export function pickSimulator(listJson: string): Simulator | undefined;

export interface IosApp {
  readonly project: string;
  readonly scheme: string;
}
export function appTestCommand(udid: string, resultBundle: string, app: IosApp): Command;
export function iosApp(dir: string): IosApp & { readonly derivedData: string };
export function appBuildCommand(
  udid: string,
  app: IosApp & { readonly derivedData: string },
): Command;
export function xcodeBundleOf(developerDir: string): string | undefined;
export function simulatorApps(developerDir: string): string[];
export function openSimulatorCommands(apps: readonly string[]): Command[];
export function builtApp(app: { readonly scheme: string; readonly derivedData: string }): string;
export function runIos(
  dir: string,
  options?: { readonly test?: boolean; readonly log?: (line: string) => void },
): Promise<boolean>;
