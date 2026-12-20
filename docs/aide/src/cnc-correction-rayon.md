# Correction de rayon : quel côté du trait ?

La machine ne connaît qu'un point de la fraise : son centre, qu'on appelle le **point piloté**. Le G-code donne la trajectoire de ce centre. Ce qui coupe la matière, c'est le bord de la fraise, à un rayon de là : c'est le **point générateur**.

Si le centre suit exactement le trait de votre dessin, la fraise mange un demi-diamètre de chaque côté. Avec une fraise de 6 mm, une pièce de 50 mm sort à 44 mm, et un trou de 20 mm sort à 26 mm.

<svg viewBox="0 0 520 220" width="520" xmlns="http://www.w3.org/2000/svg" font-family="sans-serif" font-size="13">
  <rect x="20" y="20" width="480" height="180" fill="#f4efe6" stroke="#999"/>
  <rect x="140" y="60" width="240" height="100" fill="#d9c7a6" stroke="#333" stroke-width="2"/>
  <text x="200" y="115">pièce voulue</text>
  <rect x="122" y="42" width="276" height="136" fill="none" stroke="#1f6fb5" stroke-width="2" stroke-dasharray="6 4"/>
  <circle cx="122" cy="110" r="18" fill="#1f6fb5" fill-opacity="0.25" stroke="#1f6fb5"/>
  <circle cx="122" cy="110" r="3" fill="#1f6fb5"/>
  <text x="30" y="215" fill="#1f6fb5">tirets : trajet du centre (point piloté), décalé d'un rayon vers l'extérieur</text>
</svg>

## Ce que fait MakerCraft

Le type de parcours décide où passe le centre de la fraise :

- **Contour extérieur** : la fraise tourne autour de la pièce, son centre est décalé d'un rayon vers l'extérieur. La pièce garde ses cotes. C'est le bon choix pour découper une pièce dans une plaque.
- **Contour intérieur** : le centre est décalé d'un rayon vers l'intérieur. Le trou garde ses cotes. C'est le bon choix pour une ouverture traversante.
- **Sur le trait** : aucun décalage. Utile pour graver un trait ou fendre une plaque, jamais pour une pièce qui doit avoir une cote.

MakerCraft calcule lui-même le décalage avec le diamètre de l'outil choisi. Le `.nc` contient donc déjà la trajectoire corrigée : il n'utilise pas les codes G41 / G42 des commandes industrielles, que Grbl ne connaît pas.

## Gauche ou droite, sur une ligne ouverte

Sur une ligne ouverte, il n'y a ni intérieur ni extérieur. On parle de **gauche** ou de **droite** en regardant dans le sens où la fraise avance. Si le sens du trait s'inverse, la gauche devient la droite. Pour l'instant, MakerCraft usine une ligne ouverte « Sur le trait » ; le choix d'un côté viendra plus tard.

## Pourquoi ma pièce est trop petite ou trop grande ?

- **Trop petite de tout un diamètre** : le parcours est un « Contour intérieur » ou « Sur le trait » alors qu'il fallait un « Contour extérieur ».
- **Trou trop grand** : même cause, à l'envers.
- **Écart de quelques dixièmes** : le diamètre de la fraise dans la banque d'outils ne correspond pas au diamètre réel (mesurez-le au pied à coulisse), ou la fraise fléchit. Une passe de finition avec une petite surépaisseur corrige ce dernier cas.
