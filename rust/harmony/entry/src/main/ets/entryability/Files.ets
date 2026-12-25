import { common } from '@kit.AbilityKit';
import { fileIo, fileUri, picker } from '@kit.CoreFileKit';
import { hilog } from '@kit.PerformanceAnalysisKit';
import native from 'libentry.so';

// The system lets the app read a chosen file only until it closes, so each one is copied into
// the app's cache, and the app keeps its own copy.
async function copyTo(folder: string, uri: string): Promise<string> {
  const target = `${folder}/${new fileUri.FileUri(uri).name}`;
  const from = await fileIo.open(uri, fileIo.OpenMode.READ_ONLY);
  try {
    await fileIo.copyFile(from.fd, target);
  } finally {
    await fileIo.close(from);
  }
  return target;
}

export async function choose(context: common.UIAbilityContext, id: number, folder: boolean, multiple: boolean,
  extensions: string): Promise<void> {
  let paths: string[] = [];
  try {
    const options = new picker.DocumentSelectOptions();
    options.maxSelectNumber = multiple ? 500 : 1;
    if (folder) {
      options.selectMode = picker.DocumentSelectMode.FOLDER;
    } else if (extensions.length > 0) {
      options.fileSuffixFilters = [extensions.split(',').map((e: string) => `.${e}`).join(',')];
    }
    const uris = await new picker.DocumentViewPicker(context).select(options);
    if (folder && uris.length > 0) {
      paths = [new fileUri.FileUri(uris[0]).path];
    } else if (uris.length > 0) {
      const target = `${context.cacheDir}/chosen/${Date.now()}`;
      await fileIo.mkdir(target, true);
      for (const uri of uris) {
        paths.push(await copyTo(target, uri));
      }
    }
  } catch (err) {
    hilog.error(0, 'Girabrani', 'Files not chosen: %{public}s', JSON.stringify(err));
  }
  native.chosen(id, paths.join('\n'));
}
