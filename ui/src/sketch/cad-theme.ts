// The drawing surface and the input windows of the parametric sketcher, in
// the colours of the rest of the program: green-grey surfaces, blue drawing,
// orange only for what is picked and for the one button that goes on.

type Colors = Record<string, string | string[]>;

/** Every role its theme format has, from the page's own colour tokens. */
export function cadTheme(token: (name: string) => string, dark: boolean): string {
  const c = (name: string): string => token(name).trim();
  const bg = c('--bg'), panel = c('--panel'), raised = c('--panel-2'), line = c('--line'), edge = c('--line-2');
  const ink = c('--ink'), soft = c('--ink-2'), faint = c('--ink-3');
  const accent = c('--accent'), tint = c('--accent-soft'), blue = c('--sketch'), guide = c('--sketch-construction');
  const good = c('--cut'), bad = c('--stop'), warn = c('--hold'), green = c('--move'), field = dark ? bg : '#ffffff';
  const all = (value: string, ...names: string[]): Colors => Object.fromEntries(names.map((name) => [name, value]));
  const colors: Colors = {
    ...all(panel, 'app_bar', 'dialog_bg', 'dialog_body', 'dialog_footer', 'overlay', 'panel', 'toolbar', 'viewport_top', 'viewport_bottom', 'sketch_halo', 'hover_edge_halo', 'tab_on_fill_dark', 'timeline'),
    ...all(raised, 'app_bar_tab_active', 'control_fill', 'glyph_bg', 'heading_bg', 'subheading_bg', 'navigator_face', 'panel_header', 'timeline_item', 'form_soft', 'mesh_soft', 'render_soft', 'sheet_soft', 'sketch_soft', 'surface_soft'),
    ...all(edge, 'border', 'control_border', 'dialog_border', 'navigator_border', 'app_bar_separator'),
    ...all(line, 'dialog_rule'),
    ...all(ink, 'app_bar_text', 'dialog_label', 'form_ink', 'icon', 'navigator_text', 'selected_ink', 'text', 'sketch_fixed', 'icons.highlight', 'icons.sheet_light'),
    ...all(soft, 'icon_fill', 'sketch_point', 'icons.floor', 'icons.fold', 'icons.stripe'),
    ...all(faint, 'text_dim', 'form_dim', 'timeline_marker', 'body', 'icons.sheet', 'icons.sheet_2', 'icons.sky', 'sketch_group'),
    ...all(field, 'field'),
    ...all(accent, 'accent', 'form_accent', 'form_primary', 'chip', 'manipulator', 'render_accent', 'surface_accent', 'mesh_accent'),
    ...all(c('--accent-2'), 'form_tab_ink', 'mesh_ink', 'mesh_fill', 'render_ink', 'render_fill', 'surface_ink', 'surface_fill', 'form_fill'),
    ...all(tint, 'accent_soft', 'selected_bg'),
    ...all(c('--accent-ink'), 'on_accent'),
    ...all(raised, 'hover', 'navigator_hover'),
    // The drawing itself.
    ...all(blue, 'sketch', 'sketch_point_free', 'isoparm', 'hover_profile_edge', 'preview_add', 'sketch_accent', 'sketch_ink', 'agent_busy', 'icons.sheet_line', 'box_window', 'rubber_band', 'sheet_ink', 'sheet_fill'),
    ...all(good, 'sketch_locked', 'form_success', 'agent_ok', 'preview_sketch', 'box_crossing'),
    ...all(accent, 'sel_edge', 'sel_profile_edge', 'sel_vertex', 'hover_edge', 'sel_edge_rim'),
    ...all(`${accent}30`, 'sel_face', 'sel_profile', 'body_selected'),
    ...all(`${blue}14`, 'profile_fill'),
    ...all(`${blue}26`, 'hover_profile', 'origin_plane_hover'),
    ...all(guide, 'construction_geom', 'sketch_centerline', 'sketch_construction', 'preview_new', 'icons.plane', 'icons.folder', 'section_cap', 'bend_down'),
    ...all(`${guide}22`, 'construction_plane', 'origin_plane'),
    ...all(`${guide}88`, 'origin_plane_edge'),
    ...all(green, 'sketch_projected', 'icons.agent', 'bend_up'),
    ...all(soft, 'dimension', 'glyph_edge', 'glyph_text'),
    ...all(faint, 'dimension_driven'),
    ...all(bad, 'error', 'form_error', 'interference', 'icons.interference', 'sketch_lost'),
    ...all(`${bad}66`, 'preview_cut'),
    ...all(c('--stop-soft'), 'form_error_fill', 'timeline_item_error'),
    ...all(c('--move-soft'), 'form_success_fill'),
    ...all(warn, 'warning', 'icons.warning'),
    // The yellow origin gets a dark rim, and the lines through it stand out.
    ...all(dark ? bg : ink, 'body_edge', 'origin_point'),
    ...all(dark ? c('--grid-strong') : c('--grid'), 'grid'),
    ...all(edge, 'grid_major'),
    app_bar_hover: `${ink}18`, app_bar_hover_button: `${ink}22`, app_bar_hover_strong: `${ink}30`, app_bar_hover_subtle: `${ink}10`,
    'icons.glint': `${ink}80`, 'icons.marker_halo': `${panel}cc`,
    axis_x: bad, axis_y: good, axis_z: blue,
    app_bar_icon: [ink, soft, blue], logo: [soft, soft, faint], continuity: [good, blue, guide, green],
    'icons.access': [good, bad], 'icons.axes': [bad, good, blue], 'icons.curvature': [blue, good, bad], 'icons.draft': [good, guide], 'icons.paint': [bad, blue, guide],
  };
  const tones = [soft, soft, faint];
  return JSON.stringify({
    format: 'solidcraft-theme/1', name: dark ? 'OpenLaser dark' : 'OpenLaser light', base: dark ? 'dark' : 'light', provenance: 'OpenLaser', colors,
    icon_palette: { ink: panel, line: ink, 'passive-1': soft, 'passive-2': faint, 'passive-3': edge, guide: faint, solid: tones, surface: tones, mesh: tones, form: tones, sketch: [blue, blue, blue], constraint: tones, construction: [guide, guide, guide] },
  });
}
