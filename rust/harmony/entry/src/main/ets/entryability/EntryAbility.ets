import { AbilityConstant, ConfigurationConstant, UIAbility, Want } from '@kit.AbilityKit';
import { display, window } from '@kit.ArkUI';
import { hilog } from '@kit.PerformanceAnalysisKit';
import native from 'libentry.so';
import { choose } from './Files';

export default class EntryAbility extends UIAbility {
  onCreate(want: Want, launchParam: AbilityConstant.LaunchParam): void {
    const dark = this.context.config.colorMode === ConfigurationConstant.ColorMode.COLOR_MODE_DARK;
    native.configure(this.context.filesDir, display.getDefaultDisplaySync().densityPixels, dark,
      (id: number, folder: boolean, multiple: boolean, extensions: string) => {
        choose(this.context, id, folder, multiple, extensions);
      });
  }

  onWindowStageCreate(windowStage: window.WindowStage): void {
    windowStage.loadContent('pages/Index', (err) => {
      if (err.code) {
        hilog.error(0, 'Girabrani', 'Page not loaded: %{public}s', JSON.stringify(err));
      }
    });
  }
}
