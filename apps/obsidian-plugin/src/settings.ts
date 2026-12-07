/**
 * Plugin settings and settings tab.
 */

import { App, PluginSettingTab, Setting } from "obsidian";
import type KentoPlugin from "./main";

/** Insert format options. */
export type InsertFormat = "wikilink" | "markdown" | "embed";

/** Persisted settings for the kento plugin. */
export interface KentoSettings {
  /** Folder within the vault where kento exports notes. */
  folderName: string;
  /** How to format inserted references. */
  insertFormat: InsertFormat;
  /** Whether to show the ribbon icon. */
  showRibbonIcon: boolean;
}

export const DEFAULT_SETTINGS: KentoSettings = {
  folderName: "kento",
  insertFormat: "wikilink",
  showRibbonIcon: true,
};

export class KentoSettingTab extends PluginSettingTab {
  plugin: KentoPlugin;

  constructor(app: App, plugin: KentoPlugin) {
    super(app, plugin);
    this.plugin = plugin;
  }

  display(): void {
    const { containerEl } = this;
    containerEl.empty();

    new Setting(containerEl)
      .setName("kento folder")
      .setDesc(
        "Folder within the vault where kento exports notes. " +
          "Must match the --folder flag used with `kento export obsidian`."
      )
      .addText((text) =>
        text
          .setPlaceholder("kento")
          .setValue(this.plugin.settings.folderName)
          .onChange(async (value) => {
            this.plugin.settings.folderName = value || "kento";
            this.plugin.dataBridge.setFolderName(
              this.plugin.settings.folderName
            );
            await this.plugin.saveSettings();
          })
      );

    new Setting(containerEl)
      .setName("Insert format")
      .setDesc("How references are inserted into notes.")
      .addDropdown((dropdown) =>
        dropdown
          .addOption("wikilink", "Wikilink — [[note|title]]")
          .addOption("markdown", "Markdown — [title](path)")
          .addOption("embed", "Embed — ![[note]]")
          .setValue(this.plugin.settings.insertFormat)
          .onChange(async (value) => {
            this.plugin.settings.insertFormat = value as InsertFormat;
            await this.plugin.saveSettings();
          })
      );

    new Setting(containerEl)
      .setName("Show ribbon icon")
      .setDesc("Show the kento icon in the left ribbon.")
      .addToggle((toggle) =>
        toggle
          .setValue(this.plugin.settings.showRibbonIcon)
          .onChange(async (value) => {
            this.plugin.settings.showRibbonIcon = value;
            await this.plugin.saveSettings();
            this.plugin.updateRibbonIcon();
          })
      );
  }
}
