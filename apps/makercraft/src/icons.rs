//! Icônes vectorielles dessinées au Painter (pas d'emoji, pas d'image) : nettes à toutes les
//! tailles et dans les deux thèmes. Chaque icône s'inscrit dans le carré `r` donné.

use eframe::egui::{Color32, CornerRadius, Painter, Pos2, Rect, Shape, Stroke, StrokeKind, Vec2, pos2, vec2};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Icon {
    /// Fraise (atelier CNC).
    Cnc,
    /// Faisceau (atelier Laser).
    Laser,
    /// Puce (atelier PCB).
    Pcb,
    /// Engrenage (atelier Machines).
    Machines,
    Open,
    Export,
    Plug,
    Unplug,
    Play,
    Pause,
    Stop,
    Up,
    Down,
    Left,
    Right,
    Home,
    /// Loupe (zoom d'une vue 3D).
    Loupe,
    Fit,
    Info,
    Ok,
    Warn,
    Error,
    /// Sablier (atelier à venir).
    Soon,
    Unlock,
    Zero,
    Save,
    Undo,
    Redo,
    /// Déplacements rapides (tirets).
    Rapids,
    /// Un seul fichier.
    File,
    /// Chevron vers le haut (replier le ruban).
    Collapse,
    /// Chevron vers le bas (déplier).
    Expand,
    New,
    Trash,
    Line,
    Polyline,
    Rect,
    Circle,
    Arc,
    Move,
    Copy,
    Offset,
    Trim,
    Fillet,
    /// Calques (contours).
    Layers,
    Pocket,
    Drill,
    Engrave,
    /// Gravure en V : sillon entre deux bords.
    VCarve,
    /// Coups de gouge.
    Texture,
    /// Brut (pavé).
    Stock,
    /// Bride de serrage.
    Clamp,
    /// Cube (vue 3D).
    Cube,
    Check,
    /// Rangée de livres (bibliothèque d'outils).
    Library,
    /// Portique de fraiseuse (page Machines).
    Gantry,
    /// Chariot (liste d'achat).
    Cart,
    /// Carnet à spirale (journal).
    Journal,
    /// Livre ouvert (documentation).
    Book,
    /// Point d'interrogation cerclé (aide). Plus utilisée depuis le retrait du rail de l'atelier
    /// Machines ; gardée pour les rubans à venir.
    #[allow(dead_code)]
    Help,
    /// Roue crantée à 6 dents (options). Même remarque que `Help`.
    #[allow(dead_code)]
    Settings,
    /// Enveloppe (contact par courriel).
    Mail,
    /// Globe (site web).
    Globe,
    /// Deux personnes (réseau social).
    People,
    /// Cœur (soutien, Patreon).
    Heart,
    /// Chevrons de code (dépôt de sources).
    Code,
    /// Fiche d'identité (onglet Fiche).
    IdCard,
    /// Croix de déplacement (onglet Pilotage).
    Jog,
    /// Curseurs de réglage (onglet Réglages Grbl).
    Sliders,
    Ellipse,
    Polygon,
    Spline,
    Star,
    /// Trou oblong (rainure à bouts ronds).
    Oblong,
    Text,
    /// Panneau à tenons droits.
    FingerBox,
    /// Motif incrusté dans une plaque.
    Inlay,
    /// Touche à frettes.
    Frets,
    /// Pièces rangées sur une plaque.
    Nest,
    Rotate,
    Mirror,
    Scale,
    /// Couper un trait en deux (ciseaux).
    Break,
    Extend,
    Join,
    /// Décomposer un objet en segments.
    Explode,
    Chamfer,
    /// Réseau rectangulaire.
    Array,
    Group,
    /// Deux disques qui se chevauchent (booléens).
    Boolean,
    Align,
    Distribute,
    /// Œil (contour visible), barré (caché).
    Eye,
    EyeOff,
    /// Cadenas fermé (contour verrouillé).
    Lock,
    /// Cible (afficher le contour courant seul).
    Solo,
    /// Bulle (commentaires).
    Comment,
    /// Maillons de chaîne (contour lié à des parcours).
    Link,
    // variantes (clic droit sur un bouton du ruban) : points et éléments qui définissent la forme
    CircleCD,
    Circle2P,
    Circle3P,
    CircleTTR,
    CircleTTT,
    Arc3P,
    ArcSCE,
    ArcSCA,
    ArcSCL,
    ArcSEA,
    ArcSED,
    ArcSER,
    ArcCSE,
    ArcCSA,
    ArcCSL,
    ArcCont,
    EllipseAxis,
    EllipseArc,
    ArrayPolar,
    /// Point (perçage) et points multiples.
    Point,
    PointMulti,
    /// Retourner (miroir sur place) horizontalement, verticalement.
    FlipH,
    FlipV,
    /// Caler une forme par deux paires de points (source vers cible).
    AlignPts,
    /// Étirer une partie d'un tracé (fenêtre de capture).
    Stretch,
    /// Remplir le brut sans déformer.
    FillStock,
    /// Ligne de construction (infinie).
    XLine,
    /// Cote linéaire.
    Dim,
    /// Mesurer une distance.
    Measure,
    /// Contraintes (deux traits et la marque d'angle droit).
    Constraint,
    /// Réparer un tracé (deux bouts rapprochés).
    Repair,
    /// Dégagement d'angle (dogbone).
    Dogbone,
    #[expect(dead_code, reason = "réseau le long d'un tracé : en attente d'un réseau associatif dans CadCraft")]
    ArrayPath,
}

/// Point relatif au carré `r` : (0,0) coin haut gauche, (1,1) coin bas droit.
fn at(r: Rect, x: f32, y: f32) -> Pos2 {
    pos2(r.left() + x * r.width(), r.top() + y * r.height())
}

fn line(p: &Painter, r: Rect, pts: &[(f32, f32)], s: Stroke) {
    p.add(Shape::line(pts.iter().map(|&(x, y)| at(r, x, y)).collect(), s));
}

fn poly(p: &Painter, r: Rect, pts: &[(f32, f32)], fill: Color32) {
    p.add(Shape::convex_polygon(pts.iter().map(|&(x, y)| at(r, x, y)).collect(), fill, Stroke::NONE));
}

fn arrow(p: &Painter, r: Rect, dir: Vec2, s: Stroke) {
    let c = r.center();
    let d = dir * r.width() * 0.32;
    let n = vec2(-dir.y, dir.x) * r.width() * 0.22;
    p.line_segment([c - d, c + d], s);
    p.add(Shape::line(vec![c + d - dir * r.width() * 0.22 + n, c + d, c + d - dir * r.width() * 0.22 - n], s));
}

/// Dessine `icon` dans `r` avec la couleur `c`.
pub fn paint(p: &Painter, r: Rect, icon: Icon, c: Color32) {
    let w = (r.width() / 12.0).clamp(1.2, 3.0);
    let s = Stroke::new(w, c);
    let cr = CornerRadius::same((r.width() * 0.12) as u8);
    match icon {
        Icon::Cnc => {
            // broche + fraise en spirale + matière
            p.rect_stroke(Rect::from_min_max(at(r, 0.3, 0.05), at(r, 0.7, 0.32)), cr, s, StrokeKind::Middle);
            line(p, r, &[(0.42, 0.32), (0.42, 0.72)], s);
            line(p, r, &[(0.58, 0.32), (0.58, 0.72)], s);
            line(p, r, &[(0.42, 0.4), (0.58, 0.5), (0.42, 0.6), (0.58, 0.7)], s);
            line(p, r, &[(0.1, 0.9), (0.9, 0.9)], s);
            line(p, r, &[(0.42, 0.72), (0.5, 0.82), (0.58, 0.72)], s);
        }
        Icon::Laser => {
            p.rect_stroke(Rect::from_min_max(at(r, 0.32, 0.05), at(r, 0.68, 0.35)), cr, s, StrokeKind::Middle);
            line(p, r, &[(0.5, 0.35), (0.5, 0.82)], Stroke::new(w * 1.4, c));
            line(p, r, &[(0.3, 0.88), (0.7, 0.88)], s);
            line(p, r, &[(0.5, 0.82), (0.3, 0.7)], Stroke::new(w * 0.7, c));
            line(p, r, &[(0.5, 0.82), (0.7, 0.7)], Stroke::new(w * 0.7, c));
        }
        Icon::Pcb => {
            p.rect_stroke(Rect::from_min_max(at(r, 0.25, 0.25), at(r, 0.75, 0.75)), cr, s, StrokeKind::Middle);
            for k in [0.38, 0.5, 0.62] {
                line(p, r, &[(k, 0.08), (k, 0.25)], s);
                line(p, r, &[(k, 0.75), (k, 0.92)], s);
                line(p, r, &[(0.08, k), (0.25, k)], s);
                line(p, r, &[(0.75, k), (0.92, k)], s);
            }
            p.circle_filled(at(r, 0.5, 0.5), r.width() * 0.07, c);
        }
        Icon::Machines => {
            let cen = r.center();
            let ro = r.width() * 0.42;
            let ri = r.width() * 0.3;
            let teeth = 8;
            let mut pts = Vec::new();
            for i in 0..teeth * 4 {
                let a = i as f32 / (teeth * 4) as f32 * std::f32::consts::TAU;
                let rad = if (i / 2) % 2 == 0 { ro } else { ri };
                pts.push(cen + vec2(a.cos(), a.sin()) * rad);
            }
            pts.push(pts[0]);
            p.add(Shape::line(pts, s));
            p.circle_stroke(cen, r.width() * 0.13, s);
        }
        Icon::Open => {
            line(p, r, &[(0.08, 0.82), (0.08, 0.2), (0.38, 0.2), (0.46, 0.3), (0.84, 0.3), (0.84, 0.45)], s);
            line(p, r, &[(0.08, 0.82), (0.22, 0.45), (0.95, 0.45), (0.8, 0.82), (0.08, 0.82)], s);
        }
        Icon::Export => {
            line(p, r, &[(0.15, 0.55), (0.15, 0.9), (0.85, 0.9), (0.85, 0.55)], s);
            line(p, r, &[(0.5, 0.65), (0.5, 0.08)], s);
            line(p, r, &[(0.3, 0.28), (0.5, 0.08), (0.7, 0.28)], s);
        }
        Icon::Plug | Icon::Unplug => {
            line(p, r, &[(0.38, 0.08), (0.38, 0.28)], s);
            line(p, r, &[(0.62, 0.08), (0.62, 0.28)], s);
            p.rect_stroke(Rect::from_min_max(at(r, 0.24, 0.28), at(r, 0.76, 0.58)), cr, s, StrokeKind::Middle);
            line(p, r, &[(0.5, 0.58), (0.5, 0.72), (0.5, 0.92)], s);
            if icon == Icon::Unplug {
                line(p, r, &[(0.12, 0.12), (0.88, 0.88)], Stroke::new(w * 1.2, c));
            }
        }
        Icon::Play => poly(p, r, &[(0.28, 0.15), (0.85, 0.5), (0.28, 0.85)], c),
        Icon::Pause => {
            p.rect_filled(Rect::from_min_max(at(r, 0.24, 0.15), at(r, 0.42, 0.85)), CornerRadius::same(2), c);
            p.rect_filled(Rect::from_min_max(at(r, 0.58, 0.15), at(r, 0.76, 0.85)), CornerRadius::same(2), c);
        }
        Icon::Stop => {
            p.rect_filled(Rect::from_min_max(at(r, 0.2, 0.2), at(r, 0.8, 0.8)), CornerRadius::same(3), c);
        }
        Icon::Up => arrow(p, r, vec2(0.0, -1.0), s),
        Icon::Down => arrow(p, r, vec2(0.0, 1.0), s),
        Icon::Left => arrow(p, r, vec2(-1.0, 0.0), s),
        Icon::Right => arrow(p, r, vec2(1.0, 0.0), s),
        Icon::Home => {
            line(p, r, &[(0.1, 0.5), (0.5, 0.12), (0.9, 0.5)], s);
            line(p, r, &[(0.22, 0.42), (0.22, 0.88), (0.78, 0.88), (0.78, 0.42)], s);
            line(p, r, &[(0.42, 0.88), (0.42, 0.62), (0.58, 0.62), (0.58, 0.88)], s);
        }
        Icon::Loupe => {
            p.circle_stroke(at(r, 0.42, 0.42), r.width() * 0.3, s);
            line(p, r, &[(0.64, 0.64), (0.92, 0.92)], s);
        }
        Icon::Fit => {
            for (a, b, d) in [((0.1, 0.35), (0.1, 0.1), (0.35, 0.1)), ((0.65, 0.1), (0.9, 0.1), (0.9, 0.35)), ((0.9, 0.65), (0.9, 0.9), (0.65, 0.9)), ((0.35, 0.9), (0.1, 0.9), (0.1, 0.65))] {
                line(p, r, &[a, b, d], s);
            }
            p.rect_stroke(Rect::from_min_max(at(r, 0.32, 0.32), at(r, 0.68, 0.68)), CornerRadius::same(1), s, StrokeKind::Middle);
        }
        Icon::Info => {
            p.circle_stroke(r.center(), r.width() * 0.42, s);
            p.circle_filled(at(r, 0.5, 0.3), w * 0.9, c);
            line(p, r, &[(0.5, 0.45), (0.5, 0.75)], s);
        }
        Icon::Ok => {
            p.circle_filled(r.center(), r.width() * 0.45, c);
            line(p, r, &[(0.28, 0.52), (0.44, 0.68), (0.73, 0.36)], Stroke::new(w * 1.2, Color32::WHITE));
        }
        Icon::Warn => {
            poly(p, r, &[(0.5, 0.06), (0.96, 0.9), (0.04, 0.9)], c);
            line(p, r, &[(0.5, 0.36), (0.5, 0.62)], Stroke::new(w * 1.2, Color32::WHITE));
            p.circle_filled(at(r, 0.5, 0.75), w * 0.8, Color32::WHITE);
        }
        Icon::Error => {
            p.circle_filled(r.center(), r.width() * 0.45, c);
            let ws = Stroke::new(w * 1.2, Color32::WHITE);
            line(p, r, &[(0.33, 0.33), (0.67, 0.67)], ws);
            line(p, r, &[(0.67, 0.33), (0.33, 0.67)], ws);
        }
        Icon::Soon => {
            line(p, r, &[(0.22, 0.08), (0.78, 0.08)], s);
            line(p, r, &[(0.22, 0.92), (0.78, 0.92)], s);
            line(p, r, &[(0.28, 0.08), (0.28, 0.22), (0.72, 0.78), (0.72, 0.92)], s);
            line(p, r, &[(0.72, 0.08), (0.72, 0.22), (0.28, 0.78), (0.28, 0.92)], s);
            poly(p, r, &[(0.36, 0.86), (0.5, 0.7), (0.64, 0.86)], c);
        }
        Icon::Unlock => {
            p.rect_stroke(Rect::from_min_max(at(r, 0.2, 0.45), at(r, 0.8, 0.9)), cr, s, StrokeKind::Middle);
            line(p, r, &[(0.32, 0.45), (0.32, 0.28), (0.4, 0.14), (0.6, 0.14), (0.68, 0.28)], s);
        }
        Icon::Zero => {
            p.circle_stroke(r.center(), r.width() * 0.3, s);
            line(p, r, &[(0.5, 0.04), (0.5, 0.96)], Stroke::new(w * 0.7, c));
            line(p, r, &[(0.04, 0.5), (0.96, 0.5)], Stroke::new(w * 0.7, c));
        }
        Icon::Save => {
            line(p, r, &[(0.12, 0.1), (0.72, 0.1), (0.9, 0.28), (0.9, 0.9), (0.12, 0.9), (0.12, 0.1)], s);
            line(p, r, &[(0.3, 0.1), (0.3, 0.34), (0.66, 0.34), (0.66, 0.1)], s);
            p.rect_stroke(Rect::from_min_max(at(r, 0.28, 0.56), at(r, 0.74, 0.9)), CornerRadius::same(1), s, StrokeKind::Middle);
        }
        Icon::Undo | Icon::Redo => {
            let f = |x: f32| if icon == Icon::Undo { x } else { 1.0 - x };
            line(p, r, &[(f(0.2), 0.42), (f(0.62), 0.42), (f(0.82), 0.52), (f(0.86), 0.68), (f(0.78), 0.82), (f(0.6), 0.88)], s);
            line(p, r, &[(f(0.38), 0.22), (f(0.18), 0.42), (f(0.38), 0.62)], s);
        }
        Icon::Rapids => {
            for i in 0..4 {
                let a = 0.08 + i as f32 * 0.24;
                line(p, r, &[(a, 0.8 - a * 0.6), (a + 0.14, 0.8 - (a + 0.14) * 0.6)], s);
            }
            poly(p, r, &[(0.92, 0.18), (0.66, 0.2), (0.8, 0.42)], c);
        }
        Icon::File => {
            line(p, r, &[(0.2, 0.06), (0.62, 0.06), (0.82, 0.26), (0.82, 0.94), (0.2, 0.94), (0.2, 0.06)], s);
            line(p, r, &[(0.62, 0.06), (0.62, 0.26), (0.82, 0.26)], s);
            line(p, r, &[(0.34, 0.5), (0.68, 0.5)], s);
            line(p, r, &[(0.34, 0.68), (0.68, 0.68)], s);
        }
        Icon::Collapse => line(p, r, &[(0.2, 0.64), (0.5, 0.34), (0.8, 0.64)], s),
        Icon::Expand => line(p, r, &[(0.2, 0.36), (0.5, 0.66), (0.8, 0.36)], s),
        Icon::New => {
            line(p, r, &[(0.2, 0.06), (0.62, 0.06), (0.82, 0.26), (0.82, 0.94), (0.2, 0.94), (0.2, 0.06)], s);
            line(p, r, &[(0.51, 0.4), (0.51, 0.76)], s);
            line(p, r, &[(0.33, 0.58), (0.69, 0.58)], s);
        }
        Icon::Trash => {
            line(p, r, &[(0.14, 0.24), (0.86, 0.24)], s);
            line(p, r, &[(0.38, 0.24), (0.42, 0.1), (0.58, 0.1), (0.62, 0.24)], s);
            line(p, r, &[(0.24, 0.24), (0.3, 0.92), (0.7, 0.92), (0.76, 0.24)], s);
            line(p, r, &[(0.44, 0.4), (0.44, 0.78)], s);
            line(p, r, &[(0.56, 0.4), (0.56, 0.78)], s);
        }
        Icon::Line => {
            line(p, r, &[(0.15, 0.85), (0.85, 0.15)], s);
            p.circle_filled(at(r, 0.15, 0.85), w * 1.4, c);
            p.circle_filled(at(r, 0.85, 0.15), w * 1.4, c);
        }
        Icon::Polyline => {
            line(p, r, &[(0.1, 0.8), (0.35, 0.3), (0.6, 0.65), (0.9, 0.2)], s);
            for (x, y) in [(0.1, 0.8), (0.35, 0.3), (0.6, 0.65), (0.9, 0.2)] {
                p.circle_filled(at(r, x, y), w * 1.2, c);
            }
        }
        Icon::Rect => {
            p.rect_stroke(Rect::from_min_max(at(r, 0.12, 0.24), at(r, 0.88, 0.76)), CornerRadius::ZERO, s, StrokeKind::Middle);
        }
        Icon::Circle => {
            p.circle_stroke(r.center(), r.width() * 0.38, s);
            p.circle_filled(r.center(), w * 1.1, c);
        }
        Icon::Arc => {
            let pts: Vec<Pos2> = (0..=16).map(|i| { let a = std::f32::consts::PI * (1.0 + i as f32 / 16.0); at(r, 0.5 + 0.38 * a.cos(), 0.72 + 0.38 * a.sin()) }).collect();
            p.add(Shape::line(pts, s));
        }
        Icon::Move => {
            arrow(p, r, vec2(1.0, 0.0), s);
            arrow(p, r, vec2(0.0, -1.0), s);
        }
        Icon::Copy => {
            p.rect_stroke(Rect::from_min_max(at(r, 0.1, 0.3), at(r, 0.62, 0.9)), cr, s, StrokeKind::Middle);
            line(p, r, &[(0.38, 0.3), (0.38, 0.1), (0.9, 0.1), (0.9, 0.7), (0.62, 0.7)], s);
        }
        Icon::Offset => {
            p.rect_stroke(Rect::from_min_max(at(r, 0.3, 0.3), at(r, 0.7, 0.7)), CornerRadius::ZERO, s, StrokeKind::Middle);
            p.rect_stroke(Rect::from_min_max(at(r, 0.1, 0.1), at(r, 0.9, 0.9)), cr, Stroke::new(w * 0.7, c), StrokeKind::Middle);
        }
        Icon::Trim => {
            line(p, r, &[(0.5, 0.08), (0.5, 0.92)], s);
            line(p, r, &[(0.1, 0.5), (0.5, 0.5)], s);
            line(p, r, &[(0.6, 0.5), (0.9, 0.5)], Stroke::new(w * 0.6, theme_dim(c)));
        }
        Icon::Fillet => {
            line(p, r, &[(0.15, 0.9), (0.15, 0.5)], s);
            line(p, r, &[(0.5, 0.15), (0.9, 0.15)], s);
            let pts: Vec<Pos2> = (0..=10).map(|i| { let a = std::f32::consts::PI * (1.0 + 0.5 * i as f32 / 10.0); at(r, 0.5 + 0.35 * a.cos(), 0.5 + 0.35 * a.sin()) }).collect();
            p.add(Shape::line(pts, s));
        }
        Icon::Layers => {
            for dy in [0.0, 0.2, 0.4] {
                line(p, r, &[(0.5, 0.12 + dy), (0.9, 0.3 + dy), (0.5, 0.48 + dy), (0.1, 0.3 + dy), (0.5, 0.12 + dy)], s);
            }
        }
        Icon::Pocket => {
            p.rect_stroke(Rect::from_min_max(at(r, 0.1, 0.1), at(r, 0.9, 0.9)), cr, s, StrokeKind::Middle);
            for y in [0.3, 0.5, 0.7] {
                line(p, r, &[(0.24, y), (0.76, y)], Stroke::new(w * 0.8, c));
            }
        }
        Icon::Drill => {
            line(p, r, &[(0.36, 0.06), (0.36, 0.6), (0.5, 0.94), (0.64, 0.6), (0.64, 0.06)], s);
            line(p, r, &[(0.36, 0.2), (0.64, 0.34)], Stroke::new(w * 0.8, c));
            line(p, r, &[(0.36, 0.4), (0.64, 0.54)], Stroke::new(w * 0.8, c));
        }
        Icon::Engrave => {
            line(p, r, &[(0.3, 0.06), (0.5, 0.5), (0.7, 0.06)], s);
            line(p, r, &[(0.08, 0.8), (0.28, 0.66), (0.5, 0.8), (0.72, 0.66), (0.92, 0.8)], s);
        }
        Icon::VCarve => {
            line(p, r, &[(0.04, 0.42), (0.26, 0.42), (0.5, 0.9), (0.74, 0.42), (0.96, 0.42)], s);
            line(p, r, &[(0.34, 0.06), (0.34, 0.3), (0.5, 0.62), (0.66, 0.3), (0.66, 0.06)], Stroke::new(w * 0.8, c));
        }
        Icon::Texture => {
            for (x, y) in [(0.06, 0.2), (0.54, 0.2), (0.3, 0.5), (0.06, 0.8), (0.54, 0.8)] {
                line(p, r, &[(x, y), (x + 0.2, y - 0.1), (x + 0.4, y), (x + 0.2, y + 0.1), (x, y)], Stroke::new(w * 0.8, c));
            }
        }
        Icon::Stock | Icon::Cube => {
            line(p, r, &[(0.1, 0.35), (0.5, 0.15), (0.9, 0.35), (0.9, 0.7), (0.5, 0.9), (0.1, 0.7), (0.1, 0.35)], s);
            line(p, r, &[(0.1, 0.35), (0.5, 0.55), (0.9, 0.35)], s);
            line(p, r, &[(0.5, 0.55), (0.5, 0.9)], s);
        }
        Icon::Clamp => {
            p.rect_stroke(Rect::from_min_max(at(r, 0.08, 0.3), at(r, 0.92, 0.5)), cr, s, StrokeKind::Middle);
            line(p, r, &[(0.5, 0.06), (0.5, 0.3)], Stroke::new(w * 1.3, c));
            line(p, r, &[(0.1, 0.86), (0.9, 0.86)], s);
            line(p, r, &[(0.2, 0.5), (0.2, 0.86)], s);
        }
        Icon::Check => line(p, r, &[(0.15, 0.52), (0.4, 0.78), (0.86, 0.24)], Stroke::new(w * 1.3, c)),
        Icon::Library => {
            for (x0, x1) in [(0.1, 0.26), (0.3, 0.46)] {
                p.rect_stroke(Rect::from_min_max(at(r, x0, 0.12), at(r, x1, 0.88)), CornerRadius::ZERO, s, StrokeKind::Middle);
            }
            line(p, r, &[(0.56, 0.2), (0.7, 0.16), (0.9, 0.84), (0.76, 0.88), (0.56, 0.2)], s);
            line(p, r, &[(0.05, 0.94), (0.95, 0.94)], s);
        }
        Icon::Gantry => {
            line(p, r, &[(0.18, 0.86), (0.18, 0.12), (0.82, 0.12), (0.82, 0.86)], s);
            p.rect_stroke(Rect::from_min_max(at(r, 0.4, 0.2), at(r, 0.6, 0.5)), CornerRadius::ZERO, s, StrokeKind::Middle);
            line(p, r, &[(0.5, 0.5), (0.5, 0.64)], s);
            p.rect_stroke(Rect::from_min_max(at(r, 0.06, 0.7), at(r, 0.94, 0.86)), CornerRadius::ZERO, s, StrokeKind::Middle);
        }
        Icon::Cart => {
            line(p, r, &[(0.04, 0.16), (0.2, 0.16), (0.3, 0.64), (0.84, 0.64), (0.94, 0.28), (0.24, 0.28)], s);
            p.circle_stroke(at(r, 0.36, 0.82), r.width() * 0.07, s);
            p.circle_stroke(at(r, 0.78, 0.82), r.width() * 0.07, s);
        }
        Icon::Journal => {
            p.rect_stroke(Rect::from_min_max(at(r, 0.22, 0.06), at(r, 0.84, 0.94)), cr, s, StrokeKind::Middle);
            for y in [0.2, 0.4, 0.6, 0.8] {
                line(p, r, &[(0.14, y), (0.3, y)], s);
            }
            line(p, r, &[(0.42, 0.32), (0.72, 0.32)], s);
            line(p, r, &[(0.42, 0.5), (0.72, 0.5)], s);
            line(p, r, &[(0.42, 0.68), (0.62, 0.68)], s);
        }
        Icon::Book => {
            line(p, r, &[(0.5, 0.24), (0.3, 0.14), (0.06, 0.16), (0.06, 0.82), (0.3, 0.8), (0.5, 0.9), (0.7, 0.8), (0.94, 0.82), (0.94, 0.16), (0.7, 0.14), (0.5, 0.24), (0.5, 0.9)], s);
        }
        Icon::Help => {
            p.circle_stroke(r.center(), r.width() * 0.42, s);
            line(p, r, &[(0.36, 0.38), (0.4, 0.28), (0.5, 0.24), (0.6, 0.28), (0.64, 0.38), (0.6, 0.46), (0.5, 0.52), (0.5, 0.62)], s);
            p.circle_filled(at(r, 0.5, 0.75), w * 0.9, c);
        }
        Icon::Settings => {
            let cen = r.center();
            let (ro, ri) = (r.width() * 0.44, r.width() * 0.32);
            let mut pts = Vec::new();
            for i in 0..24 {
                let a = (i as f32 + 0.5) / 24.0 * std::f32::consts::TAU;
                let rad = if (i / 2) % 2 == 0 { ro } else { ri };
                pts.push(cen + vec2(a.cos(), a.sin()) * rad);
            }
            if let Some(first) = pts.first().copied() {
                pts.push(first);
            }
            p.add(Shape::line(pts, s));
            p.circle_stroke(cen, r.width() * 0.14, s);
        }
        Icon::Mail => {
            p.rect_stroke(Rect::from_min_max(at(r, 0.08, 0.22), at(r, 0.92, 0.78)), cr, s, StrokeKind::Middle);
            line(p, r, &[(0.1, 0.26), (0.5, 0.56), (0.9, 0.26)], s);
        }
        Icon::Globe => {
            p.circle_stroke(r.center(), r.width() * 0.42, s);
            line(p, r, &[(0.08, 0.5), (0.92, 0.5)], s);
            line(p, r, &[(0.5, 0.08), (0.36, 0.3), (0.32, 0.5), (0.36, 0.7), (0.5, 0.92)], s);
            line(p, r, &[(0.5, 0.08), (0.64, 0.3), (0.68, 0.5), (0.64, 0.7), (0.5, 0.92)], s);
        }
        Icon::People => {
            p.circle_stroke(at(r, 0.36, 0.32), r.width() * 0.13, s);
            line(p, r, &[(0.12, 0.82), (0.16, 0.62), (0.36, 0.52), (0.56, 0.62), (0.6, 0.82)], s);
            p.circle_stroke(at(r, 0.7, 0.36), r.width() * 0.1, s);
            line(p, r, &[(0.66, 0.56), (0.82, 0.6), (0.9, 0.78)], s);
        }
        Icon::Heart => {
            line(p, r, &[(0.5, 0.86), (0.14, 0.5), (0.1, 0.32), (0.2, 0.18), (0.36, 0.16), (0.5, 0.3), (0.64, 0.16), (0.8, 0.18), (0.9, 0.32), (0.86, 0.5), (0.5, 0.86)], s);
        }
        Icon::Code => {
            line(p, r, &[(0.3, 0.26), (0.08, 0.5), (0.3, 0.74)], s);
            line(p, r, &[(0.7, 0.26), (0.92, 0.5), (0.7, 0.74)], s);
            line(p, r, &[(0.58, 0.18), (0.42, 0.82)], s);
        }
        Icon::IdCard => {
            p.rect_stroke(Rect::from_min_max(at(r, 0.06, 0.2), at(r, 0.94, 0.8)), cr, s, StrokeKind::Middle);
            p.circle_stroke(at(r, 0.3, 0.42), r.width() * 0.08, s);
            line(p, r, &[(0.18, 0.66), (0.3, 0.56), (0.42, 0.66)], s);
            line(p, r, &[(0.54, 0.4), (0.84, 0.4)], s);
            line(p, r, &[(0.54, 0.56), (0.78, 0.56)], s);
        }
        Icon::Jog => {
            line(p, r, &[(0.5, 0.08), (0.5, 0.92)], s);
            line(p, r, &[(0.08, 0.5), (0.92, 0.5)], s);
            for pts in [[(0.38, 0.2), (0.5, 0.08), (0.62, 0.2)], [(0.38, 0.8), (0.5, 0.92), (0.62, 0.8)], [(0.2, 0.38), (0.08, 0.5), (0.2, 0.62)], [(0.8, 0.38), (0.92, 0.5), (0.8, 0.62)]] {
                line(p, r, &pts, s);
            }
        }
        Icon::Sliders => {
            for (x, k) in [(0.24, 0.32), (0.5, 0.66), (0.76, 0.44)] {
                line(p, r, &[(x, 0.08), (x, 0.92)], s);
                p.rect_filled(Rect::from_center_size(at(r, x, k), vec2(r.width() * 0.2, r.height() * 0.1)), CornerRadius::same(2), c);
            }
        }
        Icon::Ellipse => {
            let pts: Vec<Pos2> = (0..=32).map(|i| { let a = std::f32::consts::TAU * i as f32 / 32.0; at(r, 0.5 + 0.42 * a.cos(), 0.5 + 0.24 * a.sin()) }).collect();
            p.add(Shape::line(pts, s));
        }
        Icon::Polygon => {
            let pts: Vec<(f32, f32)> = (0..=6).map(|i| { let a = std::f32::consts::TAU * i as f32 / 6.0 - std::f32::consts::FRAC_PI_2; (0.5 + 0.4 * a.cos(), 0.52 + 0.4 * a.sin()) }).collect();
            line(p, r, &pts, s);
        }
        Icon::Spline => {
            let pts: Vec<Pos2> = (0..=24).map(|i| { let t = i as f32 / 24.0; at(r, 0.08 + 0.84 * t, 0.5 - 0.3 * (t * std::f32::consts::TAU).sin()) }).collect();
            p.add(Shape::line(pts, s));
        }
        Icon::Star => {
            let pts: Vec<(f32, f32)> = (0..=10).map(|i| { let a = std::f32::consts::PI * i as f32 / 5.0 - std::f32::consts::FRAC_PI_2; let k = if i % 2 == 0 { 0.44 } else { 0.18 }; (0.5 + k * a.cos(), 0.54 + k * a.sin()) }).collect();
            line(p, r, &pts, s);
        }
        Icon::Oblong => {
            p.rect_stroke(Rect::from_min_max(at(r, 0.08, 0.32), at(r, 0.92, 0.68)), CornerRadius::same((r.height() * 0.18) as u8), s, StrokeKind::Middle);
        }
        Icon::Text => {
            line(p, r, &[(0.12, 0.88), (0.5, 0.12), (0.88, 0.88)], s);
            line(p, r, &[(0.26, 0.6), (0.74, 0.6)], s);
        }
        Icon::FingerBox => {
            let pts = [(0.1, 0.3), (0.3, 0.3), (0.3, 0.12), (0.5, 0.12), (0.5, 0.3), (0.7, 0.3), (0.7, 0.12), (0.9, 0.12), (0.9, 0.88), (0.1, 0.88), (0.1, 0.3)];
            line(p, r, &pts, s);
        }
        Icon::Inlay => {
            p.rect_stroke(Rect::from_min_max(at(r, 0.08, 0.08), at(r, 0.92, 0.92)), CornerRadius::ZERO, s, StrokeKind::Middle);
            line(p, r, &[(0.5, 0.24), (0.76, 0.5), (0.5, 0.76), (0.24, 0.5), (0.5, 0.24)], s);
            line(p, r, &[(0.5, 0.38), (0.62, 0.5), (0.5, 0.62), (0.38, 0.5), (0.5, 0.38)], s);
        }
        Icon::Frets => {
            line(p, r, &[(0.06, 0.32), (0.94, 0.22), (0.94, 0.78), (0.06, 0.68), (0.06, 0.32)], s);
            for x in [0.3, 0.5, 0.66, 0.8] {
                let h = 0.18 + 0.1 * (x - 0.06) / 0.88;
                line(p, r, &[(x, 0.5 - h), (x, 0.5 + h)], s);
            }
        }
        Icon::Nest => {
            p.rect_stroke(Rect::from_min_max(at(r, 0.06, 0.12), at(r, 0.94, 0.88)), CornerRadius::ZERO, s, StrokeKind::Middle);
            line(p, r, &[(0.18, 0.76), (0.18, 0.26), (0.46, 0.76), (0.18, 0.76)], s);
            line(p, r, &[(0.32, 0.24), (0.6, 0.24), (0.6, 0.74), (0.32, 0.24)], s);
            p.circle_stroke(at(r, 0.77, 0.5), r.width() * 0.1, s);
        }
        Icon::Rotate => {
            let pts: Vec<Pos2> = (0..=20).map(|i| { let a = std::f32::consts::PI * (0.25 + 1.5 * i as f32 / 20.0); at(r, 0.5 + 0.36 * a.cos(), 0.5 - 0.36 * a.sin()) }).collect();
            p.add(Shape::line(pts, s));
            line(p, r, &[(0.62, 0.62), (0.76, 0.76), (0.9, 0.6)], s);
        }
        Icon::Mirror => {
            line(p, r, &[(0.5, 0.06), (0.5, 0.94)], Stroke::new(w * 0.6, theme_dim(c)));
            line(p, r, &[(0.4, 0.2), (0.1, 0.8), (0.4, 0.8), (0.4, 0.2)], s);
            line(p, r, &[(0.6, 0.2), (0.9, 0.8), (0.6, 0.8), (0.6, 0.2)], s);
        }
        Icon::Scale => {
            p.rect_stroke(Rect::from_min_max(at(r, 0.08, 0.5), at(r, 0.5, 0.92)), CornerRadius::ZERO, s, StrokeKind::Middle);
            line(p, r, &[(0.5, 0.5), (0.9, 0.1)], s);
            line(p, r, &[(0.62, 0.1), (0.9, 0.1), (0.9, 0.38)], s);
        }
        Icon::Break => {
            line(p, r, &[(0.06, 0.5), (0.4, 0.5)], s);
            line(p, r, &[(0.6, 0.5), (0.94, 0.5)], s);
            line(p, r, &[(0.44, 0.2), (0.56, 0.8)], Stroke::new(w * 0.7, theme_dim(c)));
        }
        Icon::Extend => {
            line(p, r, &[(0.88, 0.08), (0.88, 0.92)], s);
            line(p, r, &[(0.08, 0.5), (0.45, 0.5)], s);
            line(p, r, &[(0.55, 0.5), (0.82, 0.5)], Stroke::new(w * 0.7, theme_dim(c)));
            line(p, r, &[(0.68, 0.36), (0.82, 0.5), (0.68, 0.64)], s);
        }
        Icon::Join => {
            line(p, r, &[(0.08, 0.7), (0.42, 0.3)], s);
            line(p, r, &[(0.58, 0.3), (0.92, 0.7)], s);
            p.circle_stroke(at(r, 0.5, 0.3), w * 2.2, s);
        }
        Icon::Explode => {
            p.rect_stroke(Rect::from_min_max(at(r, 0.3, 0.3), at(r, 0.7, 0.7)), CornerRadius::ZERO, Stroke::new(w * 0.6, theme_dim(c)), StrokeKind::Middle);
            for (a, b) in [((0.3, 0.3), (0.1, 0.1)), ((0.7, 0.3), (0.9, 0.1)), ((0.3, 0.7), (0.1, 0.9)), ((0.7, 0.7), (0.9, 0.9))] {
                line(p, r, &[a, b], s);
            }
        }
        Icon::Chamfer => {
            line(p, r, &[(0.12, 0.92), (0.12, 0.42), (0.42, 0.12), (0.92, 0.12)], s);
        }
        Icon::Array => {
            for (x, y) in [(0.08, 0.08), (0.56, 0.08), (0.08, 0.56), (0.56, 0.56)] {
                p.rect_stroke(Rect::from_min_size(at(r, x, y), vec2(r.width() * 0.36, r.height() * 0.36)), CornerRadius::same(2), s, StrokeKind::Middle);
            }
        }
        Icon::Group => {
            p.rect_stroke(Rect::from_min_max(at(r, 0.08, 0.08), at(r, 0.5, 0.5)), CornerRadius::ZERO, s, StrokeKind::Middle);
            p.circle_stroke(at(r, 0.68, 0.68), r.width() * 0.22, s);
            p.rect_stroke(Rect::from_min_max(at(r, 0.02, 0.02), at(r, 0.98, 0.98)), cr, Stroke::new(w * 0.5, theme_dim(c)), StrokeKind::Middle);
        }
        Icon::Boolean => {
            p.circle_stroke(at(r, 0.38, 0.5), r.width() * 0.3, s);
            p.circle_stroke(at(r, 0.62, 0.5), r.width() * 0.3, s);
        }
        Icon::Align => {
            line(p, r, &[(0.1, 0.06), (0.1, 0.94)], s);
            p.rect_stroke(Rect::from_min_max(at(r, 0.1, 0.18), at(r, 0.82, 0.42)), CornerRadius::ZERO, s, StrokeKind::Middle);
            p.rect_stroke(Rect::from_min_max(at(r, 0.1, 0.58), at(r, 0.56, 0.82)), CornerRadius::ZERO, s, StrokeKind::Middle);
        }
        Icon::Distribute => {
            for x in [0.1, 0.4, 0.7] {
                p.rect_stroke(Rect::from_min_size(at(r, x, 0.3), vec2(r.width() * 0.2, r.height() * 0.4)), CornerRadius::ZERO, s, StrokeKind::Middle);
            }
        }
        Icon::Eye | Icon::EyeOff => {
            let top: Vec<(f32, f32)> = (0..=12).map(|i| { let t = i as f32 / 12.0; (0.06 + 0.88 * t, 0.5 - 0.32 * (std::f32::consts::PI * t).sin()) }).collect();
            let bot: Vec<(f32, f32)> = top.iter().map(|(x, y)| (*x, 1.0 - y)).collect();
            line(p, r, &top, s);
            line(p, r, &bot, s);
            p.circle_stroke(r.center(), r.width() * 0.14, s);
            if icon == Icon::EyeOff {
                line(p, r, &[(0.12, 0.88), (0.88, 0.12)], s);
            }
        }
        Icon::Lock => {
            p.rect_stroke(Rect::from_min_max(at(r, 0.2, 0.45), at(r, 0.8, 0.9)), CornerRadius::same(1), s, StrokeKind::Middle);
            line(p, r, &[(0.32, 0.45), (0.32, 0.28), (0.4, 0.14), (0.6, 0.14), (0.68, 0.28), (0.68, 0.45)], s);
        }
        Icon::Solo => {
            p.circle_stroke(r.center(), r.width() * 0.36, s);
            p.circle_filled(r.center(), r.width() * 0.14, c);
        }
        Icon::Comment => {
            line(p, r, &[(0.1, 0.16), (0.9, 0.16), (0.9, 0.7), (0.46, 0.7), (0.26, 0.9), (0.28, 0.7), (0.1, 0.7), (0.1, 0.16)], s);
            line(p, r, &[(0.24, 0.36), (0.76, 0.36)], s);
            line(p, r, &[(0.24, 0.52), (0.62, 0.52)], s);
        }
        Icon::CircleCD | Icon::Circle2P | Icon::Circle3P => {
            let (o, rad) = (r.center(), r.width() * 0.38);
            p.circle_stroke(o, rad, s);
            let dot = |q: Pos2| p.circle_filled(q, w * 1.3, c);
            match icon {
                Icon::CircleCD => {
                    p.line_segment([o - vec2(rad, 0.0), o + vec2(rad, 0.0)], s);
                    p.circle_filled(o, w * 1.1, c);
                }
                Icon::Circle2P => {
                    dot(o - vec2(rad, 0.0));
                    dot(o + vec2(rad, 0.0));
                }
                _ => {
                    dot(o - vec2(0.0, rad));
                    dot(o + vec2(-rad * 0.87, rad * 0.5));
                    dot(o + vec2(rad * 0.87, rad * 0.5));
                }
            }
        }
        Icon::CircleTTR => {
            line(p, r, &[(0.04, 0.92), (0.96, 0.92)], s);
            line(p, r, &[(0.04, 0.12), (0.62, 0.92)], s);
            let o = at(r, 0.62, 0.62);
            p.circle_stroke(o, r.width() * 0.28, s);
            p.line_segment([o, o + vec2(r.width() * 0.28, 0.0)], Stroke::new(w * 0.7, c));
        }
        Icon::CircleTTT => {
            line(p, r, &[(0.5, 0.04), (0.96, 0.9), (0.04, 0.9), (0.5, 0.04)], s);
            p.circle_stroke(at(r, 0.5, 0.62), r.width() * 0.25, s);
        }
        Icon::Arc3P | Icon::ArcSCE | Icon::ArcSCA | Icon::ArcSCL | Icon::ArcSEA | Icon::ArcSED | Icon::ArcSER | Icon::ArcCSE | Icon::ArcCSA | Icon::ArcCSL => {
            // demi-cercle supérieur : départ à gauche, fin à droite, centre en bas au milieu
            let o = at(r, 0.5, 0.72);
            let rad = r.width() * 0.38;
            let pts: Vec<Pos2> = (0..=16).map(|i| { let a = std::f32::consts::PI * (1.0 + i as f32 / 16.0); o + vec2(rad * a.cos(), rad * a.sin()) }).collect();
            p.add(Shape::line(pts, s));
            let (st, en, mid) = (o - vec2(rad, 0.0), o + vec2(rad, 0.0), o - vec2(0.0, rad));
            let dot = |q: Pos2| p.circle_filled(q, w * 1.3, c);
            let thin = Stroke::new(w * 0.7, c);
            let centre = || {
                p.line_segment([o - vec2(w * 2.0, 0.0), o + vec2(w * 2.0, 0.0)], thin);
                p.line_segment([o - vec2(0.0, w * 2.0), o + vec2(0.0, w * 2.0)], thin);
            };
            match icon {
                Icon::Arc3P => {
                    dot(st);
                    dot(mid);
                    dot(en);
                }
                Icon::ArcSCE | Icon::ArcCSE => {
                    dot(st);
                    dot(en);
                    centre();
                }
                Icon::ArcSCA | Icon::ArcCSA => {
                    dot(st);
                    centre();
                    p.line_segment([o, st], thin);
                    p.line_segment([o, en], thin);
                }
                Icon::ArcSCL | Icon::ArcCSL => {
                    dot(st);
                    centre();
                    p.extend(Shape::dashed_line(&[st, en], thin, w * 2.0, w * 1.5));
                }
                Icon::ArcSEA => {
                    dot(st);
                    dot(en);
                    p.line_segment([o, st], thin);
                    p.line_segment([o, en], thin);
                }
                Icon::ArcSED => {
                    dot(st);
                    dot(en);
                    p.line_segment([st, st - vec2(0.0, rad * 0.9)], thin);
                }
                _ => {
                    dot(st);
                    dot(en);
                    p.line_segment([o, mid], thin);
                }
            }
        }
        Icon::ArcCont => {
            line(p, r, &[(0.04, 0.85), (0.4, 0.85)], s);
            let o = at(r, 0.4, 0.5);
            let rad = r.height() * 0.35;
            let pts: Vec<Pos2> = (0..=12).map(|i| { let a = std::f32::consts::FRAC_PI_2 - std::f32::consts::PI * i as f32 / 12.0; o + vec2(rad * a.cos(), rad * a.sin()) }).collect();
            p.add(Shape::line(pts, s));
        }
        Icon::EllipseAxis => {
            let pts: Vec<Pos2> = (0..=32).map(|i| { let a = std::f32::consts::TAU * i as f32 / 32.0; at(r, 0.5 + 0.42 * a.cos(), 0.5 + 0.24 * a.sin()) }).collect();
            p.add(Shape::line(pts, s));
            line(p, r, &[(0.08, 0.5), (0.92, 0.5)], Stroke::new(w * 0.7, c));
            p.circle_filled(at(r, 0.08, 0.5), w * 1.3, c);
            p.circle_filled(at(r, 0.92, 0.5), w * 1.3, c);
        }
        Icon::EllipseArc => {
            let pts: Vec<Pos2> = (0..=20).map(|i| { let a = std::f32::consts::PI * (1.0 + i as f32 / 20.0); at(r, 0.5 + 0.42 * a.cos(), 0.62 + 0.3 * a.sin()) }).collect();
            p.add(Shape::line(pts, s));
        }
        Icon::ArrayPolar => {
            p.circle_stroke(r.center(), r.width() * 0.32, Stroke::new(w * 0.6, c));
            for k in 0..6 {
                let a = std::f32::consts::TAU * k as f32 / 6.0;
                let q = r.center() + vec2(r.width() * 0.32 * a.cos(), r.width() * 0.32 * a.sin());
                p.rect_stroke(Rect::from_center_size(q, vec2(r.width() * 0.18, r.width() * 0.18)), CornerRadius::same(1), s, StrokeKind::Middle);
            }
        }
        Icon::ArrayPath => {
            line(p, r, &[(0.06, 0.8), (0.3, 0.5), (0.6, 0.55), (0.94, 0.2)], Stroke::new(w * 0.6, c));
            for (x, y) in [(0.12, 0.72), (0.42, 0.48), (0.82, 0.32)] {
                p.rect_stroke(Rect::from_center_size(at(r, x, y), vec2(r.width() * 0.2, r.width() * 0.2)), CornerRadius::same(1), s, StrokeKind::Middle);
            }
        }
        Icon::Point => {
            line(p, r, &[(0.2, 0.5), (0.8, 0.5)], Stroke::new(w * 0.6, c));
            line(p, r, &[(0.5, 0.2), (0.5, 0.8)], Stroke::new(w * 0.6, c));
            p.circle_filled(r.center(), w * 1.6, c);
        }
        Icon::PointMulti => {
            for (x, y) in [(0.22, 0.3), (0.72, 0.24), (0.5, 0.74), (0.85, 0.7)] {
                p.circle_filled(at(r, x, y), w * 1.4, c);
            }
        }
        Icon::FlipH | Icon::FlipV => {
            let tri_l: [(f32, f32); 4] = [(0.42, 0.18), (0.42, 0.82), (0.08, 0.82), (0.42, 0.18)];
            let tri_r: [(f32, f32); 4] = [(0.58, 0.18), (0.58, 0.82), (0.92, 0.82), (0.58, 0.18)];
            let f = |q: (f32, f32)| if icon == Icon::FlipH { q } else { (q.1, q.0) };
            line(p, r, &tri_l.map(f), s);
            let pts: Vec<Pos2> = tri_r.iter().map(|q| { let (x, y) = f(*q); at(r, x, y) }).collect();
            p.extend(Shape::dashed_line(&pts, s, w * 2.0, w * 1.5));
            let axis = if icon == Icon::FlipH { [(0.5, 0.04), (0.5, 0.96)] } else { [(0.04, 0.5), (0.96, 0.5)] };
            line(p, r, &axis, Stroke::new(w * 0.6, c));
        }
        Icon::AlignPts => {
            p.rect_stroke(Rect::from_min_max(at(r, 0.06, 0.5), at(r, 0.4, 0.9)), CornerRadius::ZERO, Stroke::new(w * 0.7, c), StrokeKind::Middle);
            line(p, r, &[(0.52, 0.52), (0.94, 0.1), (0.94, 0.52), (0.52, 0.52)], s);
            p.circle_filled(at(r, 0.06, 0.9), w * 1.3, c);
            p.circle_filled(at(r, 0.52, 0.52), w * 1.3, c);
        }
        Icon::Stretch => {
            line(p, r, &[(0.08, 0.7), (0.08, 0.3), (0.62, 0.3), (0.92, 0.5), (0.62, 0.7), (0.08, 0.7)], s);
            p.extend(Shape::dashed_line(&[at(r, 0.5, 0.14), at(r, 0.98, 0.14), at(r, 0.98, 0.86), at(r, 0.5, 0.86), at(r, 0.5, 0.14)], Stroke::new(w * 0.6, c), w * 2.0, w * 1.5));
        }
        Icon::FillStock => {
            p.rect_stroke(Rect::from_min_max(at(r, 0.06, 0.14), at(r, 0.94, 0.86)), CornerRadius::ZERO, Stroke::new(w * 0.7, c), StrokeKind::Middle);
            p.circle_stroke(r.center(), r.height() * 0.3, s);
            line(p, r, &[(0.24, 0.5), (0.06, 0.5)], s);
            line(p, r, &[(0.76, 0.5), (0.94, 0.5)], s);
        }
        Icon::XLine => {
            p.extend(Shape::dashed_line(&[at(r, 0.02, 0.9), at(r, 0.98, 0.1)], s, w * 3.0, w * 1.5));
            p.circle_filled(r.center(), w * 1.4, c);
        }
        Icon::Dim => {
            line(p, r, &[(0.1, 0.3), (0.1, 0.85)], Stroke::new(w * 0.6, c));
            line(p, r, &[(0.9, 0.3), (0.9, 0.85)], Stroke::new(w * 0.6, c));
            line(p, r, &[(0.1, 0.55), (0.9, 0.55)], s);
            line(p, r, &[(0.22, 0.45), (0.1, 0.55), (0.22, 0.65)], s);
            line(p, r, &[(0.78, 0.45), (0.9, 0.55), (0.78, 0.65)], s);
        }
        Icon::Measure => {
            p.rect_stroke(Rect::from_min_max(at(r, 0.04, 0.35), at(r, 0.96, 0.7)), CornerRadius::same(1), s, StrokeKind::Middle);
            for k in 1..8 {
                let x = 0.04 + 0.115 * k as f32;
                line(p, r, &[(x, 0.35), (x, if k % 2 == 0 { 0.55 } else { 0.47 })], Stroke::new(w * 0.6, c));
            }
        }
        Icon::Constraint => {
            line(p, r, &[(0.15, 0.1), (0.15, 0.85), (0.9, 0.85)], s);
            line(p, r, &[(0.15, 0.62), (0.38, 0.62), (0.38, 0.85)], Stroke::new(w * 0.6, c));
            p.circle_filled(at(r, 0.15, 0.1), w * 1.3, c);
            p.circle_filled(at(r, 0.9, 0.85), w * 1.3, c);
        }
        Icon::Repair => {
            line(p, r, &[(0.06, 0.7), (0.42, 0.3)], s);
            line(p, r, &[(0.58, 0.3), (0.94, 0.7)], s);
            p.extend(Shape::dashed_line(&[at(r, 0.42, 0.3), at(r, 0.58, 0.3)], Stroke::new(w * 0.6, c), w * 1.5, w));
            p.circle_stroke(at(r, 0.5, 0.3), r.width() * 0.12, Stroke::new(w * 0.6, c));
        }
        Icon::Dogbone => {
            line(p, r, &[(0.08, 0.9), (0.08, 0.42), (0.42, 0.42)], s);
            line(p, r, &[(0.08, 0.9), (0.92, 0.9), (0.92, 0.42), (0.58, 0.42)], s);
            p.circle_stroke(at(r, 0.5, 0.3), r.width() * 0.14, s);
        }
        Icon::Link => {
            let k = CornerRadius::same((r.width() * 0.16) as u8);
            p.rect_stroke(Rect::from_min_max(at(r, 0.06, 0.32), at(r, 0.56, 0.68)), k, s, StrokeKind::Middle);
            p.rect_stroke(Rect::from_min_max(at(r, 0.44, 0.32), at(r, 0.94, 0.68)), k, s, StrokeKind::Middle);
        }
    }
}

/// Variante atténuée d'une couleur (traits secondaires).
fn theme_dim(c: Color32) -> Color32 {
    Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), 110)
}
