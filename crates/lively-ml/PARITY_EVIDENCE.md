# Parity evidence

| Row | Status | Test name | What is missing |
|---|---|---|---|
| ML-01 | partly | `missing_model_downloads_latest_asset_with_progress_and_safe_extraction` | The store handles the download flow with an injected HTTP transport. Application HTTPS wiring remains open. |
| ML-03 | proven | `wallpaper_images_drop_source_exif_metadata`, `large_pictures_are_fitted_into_3840`, `writes_the_files_the_template_expects` | None for the requested image handling. Rust applies EXIF orientation before dropping metadata. |
| ML-04 | partly | `resize_keeps_width_and_height_apart`, `resize_enlarges_a_non_square_image`, `preprocessing_matches_hand_computed_values`, `normalisation_matches_hand_computed_values`, `runs_a_non_square_model` | A comparison with the real upstream MiDaS model remains open. |
| ML-06 | proven | `writes_the_files_the_template_expects`, `thumbnail_fills_the_frame_with_a_centred_crop` | None in the ML crate. The caller supplies the description and application version. |
| ML-08 | proven | `a_corrupt_onnx_model_returns_the_runtime_error_without_a_wallpaper`, `a_failure_removes_the_unfinished_folder` | Both failure paths were verified. Cleanup can still fail if the filesystem refuses both deletion attempts. |
| GAL-13 | partly | `gallery_cache_uses_the_selected_profile`, `pictures_are_cached_for_twelve_hours` | The gallery crate resolves the identity path and tests expiry. The UI must use the profile-based path. |
