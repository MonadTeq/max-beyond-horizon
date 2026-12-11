//! Archive loading: sprites, palettes and the asset report.
//!
//! Split from `assets` under HR-2.2; behaviour-neutral.

use super::*;

/// The `.WRL` directory of the game data: the explicit `world_dir`, otherwise the
/// directory next to the configured `MAX.RES`.
///
/// The planet minimaps of the setup screens and of the Multiplayer Setup Menu read
/// their maps from here ([`Assets::load`] resolves the archive first and keeps its own
/// fallback — a configured path that does not exist must not shadow a discovered one).
pub fn resolved_world_dir(config: &crate::AppConfig) -> std::path::PathBuf {
    config
        .world_dir
        .clone()
        .or_else(|| config.max_res.parent().map(std::path::Path::to_path_buf))
        .unwrap_or_default()
}

impl Assets {
    /// Loads the mandatory data and sprites from [`UNIT_SPRITES`].
    ///
    /// # Errors
    ///
    /// `MAX.RES`/`PATCHES.RES`/`COLOR.PAL` are unreadable or there is no planet map
    /// (neither a `.WRL` file nor an archive resource) — [`Err`] with context
    /// (path/resource name). A missing sprite — only a record in
    /// [`Self::warnings`].
    pub fn load(config: &AppConfig) -> Result<Self> {
        // TC-1109: `MAX.RES` is also searched from the exe directory/upwards, not only by
        // the config (launching `bin\release\max_app.exe` from a foreign CWD).
        let (max_res_path, max_res_warning) = resolve_max_res(config);
        let max_res = ResArchive::open(&max_res_path).with_context(|| {
            format!(
                "не удалось открыть {} (искали также рядом с exe; проверьте --data-dir/--max-res)",
                max_res_path.display()
            )
        })?;
        // Assets and data_hash are separate: `config.patches_res` may deliberately be
        // missing (a server without PATCHES.RES), then the archive is taken from the
        // fallback, while the hash is still computed by the handshake path.
        let (patches_path, patches_warning) = resolve_patches_res(config);
        let patches_res = ResArchive::open(&patches_path)
            .with_context(|| format!("не удалось открыть {}", patches_path.display()))?;
        let (palette_path, palette_warning) = resolve_color_pal(config);
        let palette = Palette::load(&palette_path)
            .with_context(|| format!("не удалось прочитать {}", palette_path.display()))?;
        let brightness = BrightnessLut::build(&palette);

        let world_name = world_asset_name(config.planet);
        // The original game keeps `.WRL` as separate files next to `MAX.RES`
        // (the archive contains only `snow_1.w`/`green_1.` strings — file names).
        // But some builds pack `.WRL` inside `MAX.RES`, so the order is
        // this: a file in `world_dir` → an archive resource.
        let world_dir = config
            .world_dir
            .clone()
            .or_else(|| max_res_path.parent().map(std::path::Path::to_path_buf))
            .unwrap_or_default();
        let world_file = world_dir.join(format!("{world_name}.WRL"));
        let (world, world_source) = if world_file.is_file() {
            let source = world_file.display().to_string();
            let world = WrlMap::open(&world_file)
                .with_context(|| format!("не удалось разобрать {source}"))?;
            (world, source)
        } else {
            let bytes = max_res.read(world_name).with_context(|| {
                format!(
                    "нет {world_name}.WRL в {} и нет ресурса {world_name} в {}",
                    world_dir.display(),
                    max_res_path.display()
                )
            })?;
            let world = WrlMap::parse(bytes)
                .with_context(|| format!("не удалось разобрать ресурс {world_name}"))?;
            (world, format!("{}:{world_name}", max_res_path.display()))
        };

        let mut warnings = Vec::new();

        if let Some(warning) = max_res_warning {
            warnings.push(warning);
        }
        if let Some(warning) = patches_warning {
            warnings.push(warning);
        }
        if let Some(warning) = palette_warning {
            warnings.push(warning);
        }
        let mut sprites = Vec::with_capacity(UNIT_SPRITES.len());

        for (unit_type, sprite_name, shadow_name) in UNIT_SPRITES {
            let Ok(bytes) = max_res.read(sprite_name) else {
                warnings.push(format!("нет спрайта {sprite_name} ({unit_type:?})"));
                continue;
            };
            let sheet = match decode_sprite(bytes) {
                Ok(sheet) => sheet,
                Err(error) => {
                    warnings.push(format!("спрайт {sprite_name} не разобрался: {error}"));
                    continue;
                }
            };

            let mut shadow = None;
            let mut loaded_shadow_name = None;

            if let Some(name) = shadow_name {
                match max_res.read(name).map_err(|error| error.to_string()) {
                    Ok(bytes) => match decode_shadow(bytes) {
                        Ok(decoded) => {
                            shadow = Some(decoded);
                            loaded_shadow_name = Some(name.to_string());
                        }
                        Err(error) => warnings.push(format!("тень {name} не разобралась: {error}")),
                    },
                    Err(error) => warnings.push(format!("нет тени {name}: {error}")),
                }
            }

            let frame_info = crate::cargo_unit_data::unit_frame_data(unit_type)
                .and_then(|name| max_res.read(name).ok())
                .and_then(FrameInfo::decode);

            sprites.push(LoadedSprite {
                unit_type,
                sprite_name: sprite_name.to_string(),
                shadow_name: loaded_shadow_name,
                sheet,
                shadow,
                frame_info,
            });
        }

        // 1:1 window chrome (`FRAMEPIC` + panels) — optional: without it the renderer
        // works in the former full-screen mode.
        let chrome = crate::chrome::Chrome::load(&max_res);

        // Game system palette: slots 0..63 and 160..255 — the window palette
        // (`FRAMEPIC`; C++ `WindowManager_LoadBigImage(..., palette_from_image=true)`),
        // slots 64..159 — the world palette (`World::ApplyPaletteAndTints`,
        // `world.cpp:329`: `WindowManager_ColorPalette[i] = palette[i] / 4`,
        // i.e. **the same slot index** i from 64*3 to 160*3). It is these slots
        // that the palette cycles rotate (`World::InitColorCycles`), so sprites are
        // drawn with the system palette, while `COLOR.PAL` remains the source of the
        // brightness tables. Without `FRAMEPIC` (e.g. synthetic tests) `COLOR.PAL`
        // is taken.
        let system_palette = {
            let ui_palette = chrome
                .as_ref()
                .map(|chrome| chrome.frame.palette)
                .or_else(|| {
                    max_res
                        .read("FRAMEPIC")
                        .ok()
                        .and_then(|bytes| BigImage::decode(bytes).ok().map(|image| image.palette))
                });
            let fallback = palette.to_rgb_bytes();
            let mut bytes = ui_palette
                .as_ref()
                .map(|entries| entries.to_vec())
                .filter(|entries| entries.len() >= max_render::palette::PALETTE_BYTES)
                .unwrap_or(fallback);
            let world_palette = world.palette();

            system_palette_bytes(&mut bytes, world_palette.as_slice());

            Palette::from_rgb8(&bytes).unwrap_or_else(|_| palette.clone())
        };

        let panels = crate::panels::Panels::load(&max_res);
        let menu = crate::menu::MenuAssets::load(&max_res);
        let build_menu = crate::buildmenu::BuildMenuAssets::load(&max_res);
        // V70 save/load window (`LOADPIC` + `FILE*_UP/DN` + buttons), P3.
        let save_load = crate::saveload::SaveLoadAssets::load(&max_res);
        // Upgrades screen (`UPGRADE` + `UPG*` + `BLD*` + `SEL*`), P6.
        let upgrade = crate::upgrademenu::UpgradeMenuAssets::load(&max_res);
        // Research screen (`RSRCHPIC` + `I_*` icons + arrows + slider).
        let research = crate::researchmenu::ResearchMenuAssets::load(&max_res);
        // In-game chat window (`CHATWNDO` + `CHTSND`/`CHTCAN`/`CHTHLP` + `CHT*`).
        let chat = crate::chatmenu::ChatMenuAssets::load(&max_res);
        // Debug quick-build panel (`QWKBUILD` + `QWK*`).
        let quick_build = crate::quickbuild::QuickBuildAssets::load(&max_res);
        // Help window (`HELPFRAM` + `HELPOK` + scrolling) — all Help screens.
        let help = crate::helpmenu::HelpMenuAssets::load(&max_res);
        // `Preferences`/`Setup` dialog (`PREFSPIC` + `PRF*` + checkboxes + fields).
        let preferences = crate::preferences::PreferencesAssets::load(&max_res);
        // Unit command menu (`UNTBTN_U`/`UNTBTN_D`, 42×21).
        let unit_menu = crate::unitmenu::UnitMenuAssets::load(&max_res);
        // Unit statistics window (`STATS` + `BLDONE`/`BLDHLP`), `UnitStats_Menu`.
        let unit_stats = crate::unitstats::UnitStatsAssets::load(&max_res);

        if !unit_stats.is_ready() {
            warnings.push(
                "UnitStats: STATS не загрузился — окно статистики на рамке-заглушке".to_string(),
            );
        }
        // Self-destruct dialog (`SELFDSTR` + `SLFDAR`/`SLFDCN`/`SLFDOPN`/`SLFDOK`).
        let self_destruct = crate::selfdestruct::SelfDestructAssets::load(&max_res);
        // Mine extraction allocation dialog (`ALLOCFRM` + `BAR*` + `LFARO/RTARO`).
        let alloc = crate::allocmenu::AllocMenuAssets::load(&max_res);
        // X-FER window (`XFERPIC` + `XFR*` + `SMBR*`), C++ `TransferMenu`.
        let transfer = crate::transfermenu::TransferMenuAssets::load(&max_res);
        // Repair shop slot list (`DEPOTFRM`/`HANGRFRM` + `DPT*`), C++
        // `RepairShopMenu`.
        let repair_shop = crate::repairshopmenu::RepairShopAssets::load(&max_res);
        // Reports screen (`REP_FRME` + `DPT*` + checkboxes), C++ `ReportMenu`.
        let reports = crate::reports::ReportsAssets::load(&max_res);

        if !reports.is_ready() {
            warnings.push(
                "Reports: REP_FRME/DPTMNU* не загрузились — экран отчётов не рисуется".to_string(),
            );
        }
        // Mobilization screen (`CARGOPIC` + `CRG*` + bars + `I_*` icons).
        let cargo = crate::mobilize::CargoMenuAssets::load(&max_res);

        if !cargo.is_ready() {
            warnings.push(
                "CargoMenu: CARGOPIC/BLDONE/BLDCAN не загрузились — мобилизация на рамках"
                    .to_string(),
            );
        }

        if !upgrade.is_ready() {
            warnings.push(
                "UpgradeMenu: UPGRADE/BLDONE/BLDCAN не загрузились — экран на рамках".to_string(),
            );
        }

        if !research.is_ready() {
            warnings.push(
                "ResearchMenu: RSRCHPIC/DPTBAY/PRFSLIDE не загрузились — экран на рамках"
                    .to_string(),
            );
        }

        if !help.is_ready() {
            warnings.push(
                "HelpMenu: HELPFRAM/HELPOK не загрузились — окно помощи на рамках".to_string(),
            );
        }

        if !chat.is_ready() {
            warnings.push(
                "ChatMenu: CHATWNDO/CHTSND/CHTCAN не загрузились — окно чата не рисуется"
                    .to_string(),
            );
        }

        if !preferences.is_ready() {
            warnings.push(
                "Preferences: PREFSPIC/PRFSLIT/PRFSLIDE/UNCHKED/CHECKED/PRF* не загрузились — диалог на рамках"
                    .to_string(),
            );
        }

        if !unit_menu.is_ready() {
            warnings.push(
                "UnitMenu: UNTBTN_U/UNTBTN_D не загрузились — меню команд не рисуется".to_string(),
            );
        }

        if !alloc.is_ready() {
            warnings.push(
                "AllocMenu: ALLOCFRM/BARRAW/BARTAPE не загрузились — распределение шахты не рисуется"
                    .to_string(),
            );
        }

        if !transfer.is_ready() {
            warnings.push(
                "TransferMenu: XFERPIC/XFR*/SMBRRAW не загрузились — окно x-fer не рисуется"
                    .to_string(),
            );
        }

        if !save_load.is_ready() {
            warnings.push(
                "SaveLoad: LOADPIC/FILE*_UP не загрузились — окно сохранения на рамках".to_string(),
            );
        }

        if !build_menu.is_ready() {
            warnings.push(
                "BuildMenu: FACBUILD/CONBUILD или кнопки BLD* не загрузились — экран на рамках"
                    .to_string(),
            );
        }

        if menu.is_none() {
            warnings.push(
                "меню на оригинальных ресурсах (MAINPIC/BLANK_*/MNUBTN*/…) не загрузилось"
                    .to_string(),
            );
        }

        if chrome.is_some() && panels.is_none() {
            warnings.push(
                "FRAMEPIC есть, а картинки панелей (FILES_OF/ENDTRN_U/…) не загрузились"
                    .to_string(),
            );
        }

        // Cursors: 30 `Cursor_ResourceLut` resources (`cursor.cpp:55-58`).
        let cursors = CursorSet::load(&max_res);
        if cursors.loaded() < max_assets::CURSOR_COUNT {
            warnings.push(format!(
                "курсоры: загрузилось {}/{} (нет: {})",
                cursors.loaded(),
                max_assets::CURSOR_COUNT,
                cursors.missing().join(", ")
            ));
        }

        // Resource markers: real map sprites instead of colored dots.
        let resource_markers = ResourceMarkers::load(&max_res);
        if !resource_markers.is_ready() {
            warnings.push("маркеры ресурсов (RAWMSK*/FUELMK*/GOLDMK*) не загрузились".to_string());
        }

        // Construction markers `BLDMRK1..5` (`DrawMap_BuildMarkImages`): 62×62,
        // drawn at the cell center (hotspot `ulx/uly` from the resource header).
        let mut build_markers = Vec::with_capacity(5);
        for index in 1..=5 {
            let name = format!("BLDMRK{index}");

            match max_res
                .read(&name)
                .ok()
                .and_then(|bytes| SimpleImage::decode(bytes).ok())
            {
                Some(image) => build_markers.push(image),
                None => warnings.push(format!("маркер стройки {name} не загрузился")),
            }
        }

        // Planet pictures `SNOW_PIC + world/6` — for the planet selection screen.
        let mut planet_pictures = Vec::with_capacity(PLANET_GROUP_PICTURES.len());
        for name in PLANET_GROUP_PICTURES {
            match max_res.read(name) {
                Ok(bytes) => match BigImage::decode(bytes) {
                    Ok(image) => planet_pictures.push(image),
                    Err(error) => {
                        warnings.push(format!("картинка планеты {name} не разобралась: {error}"))
                    }
                },
                Err(error) => warnings.push(format!("нет картинки планеты {name}: {error}")),
            }
        }

        if planet_pictures.len() != PLANET_GROUP_PICTURES.len() {
            warnings.push(format!(
                "картинки планет: загрузилось {}/{}",
                planet_pictures.len(),
                PLANET_GROUP_PICTURES.len()
            ));
        }

        // Portrait FLC animations (`WINDOW_CORNER_FLIC`, 128×128). In `MAX.RES`
        // 71 `F_*` records, whose body is an ASCIIZ name of a `*.FLC` next to the archive
        // (like the `*.SPW` references): we load the file from disk, the frames are decoded by
        // `max_assets::flic`.
        let flic_dir = max_res_path
            .parent()
            .map(Path::to_path_buf)
            .unwrap_or_default();
        let flc_files = flc_index(&flic_dir);
        let mut flics: BTreeMap<String, Arc<Flic>> = BTreeMap::new();
        let mut missing_flics: Vec<String> = Vec::new();

        for (unit_type, ..) in UNIT_SPRITES {
            let Some(tag) = crate::cargo_unit_data::unit_flic(unit_type) else {
                continue;
            };

            if flics.contains_key(tag) {
                continue;
            }

            let Some(file_name) = max_res.file_reference(tag) else {
                missing_flics.push(format!("{tag}: нет записи-ссылки в MAX.RES"));
                continue;
            };

            let Some(path) = flc_files.get(&file_name.to_ascii_lowercase()) else {
                missing_flics.push(format!("{tag}: нет файла {file_name} рядом с MAX.RES"));
                continue;
            };

            match Flic::open(path) {
                Ok(flic) => {
                    flics.insert(tag.to_string(), Arc::new(flic));
                }
                Err(error) => missing_flics.push(format!("{tag} ({file_name}): {error}")),
            }
        }

        if !missing_flics.is_empty() {
            warnings.push(format!(
                "FLC-анимации портретов: загрузилось {}/{} ({})",
                flics.len(),
                flics.len() + missing_flics.len(),
                missing_flics.join("; ")
            ));
        }

        // Intro video: `INTROFLC` — a reference to `maxint.mve` next to MAX.RES.
        // The file is not read here (71 MB); the `Introduction` screen will open it itself.
        let mve_files = mve_index(&flic_dir);
        let intro_mve = max_res
            .file_reference("INTROFLC")
            .and_then(|file_name| mve_files.get(&file_name.to_ascii_lowercase()).cloned());

        if intro_mve.is_none() && max_res.file_reference("INTROFLC").is_some() {
            warnings.push("Intro: INTROFLC есть в MAX.RES, но файла *.mve рядом нет".to_string());
        }

        Ok(Self {
            max_res,
            chrome,
            panels,
            menu,
            build_menu: Some(build_menu),
            save_load: Some(save_load),
            upgrade: Some(upgrade),
            research: Some(research),
            chat: Some(Box::new(chat)),
            quick_build: Some(Box::new(quick_build)),
            help: Some(help),
            preferences: Some(preferences),
            unit_menu: Some(unit_menu),
            unit_stats: Some(unit_stats),
            self_destruct: Some(self_destruct),
            alloc: Some(alloc),
            transfer: Some(transfer),
            repair_shop: Some(Box::new(repair_shop)),
            reports: Some(reports),
            cargo: Some(cargo),
            intro_mve,
            cursors: Some(cursors),
            resource_markers,
            build_markers,
            planet_pictures,
            flics,
            patches_res,
            palette,
            system_palette,
            brightness,
            planet: config.planet,
            world_name: world_name.to_string(),
            world_source,
            terrain: max_render::terrain::TerrainAtlas::from_wrl(&world),
            world,
            sprites,
            warnings,
        })
    }
}
