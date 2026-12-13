"""Build the Daryastan/Nahrabad street set in Blender."""

import argparse
import math
import random
import sys
from pathlib import Path

import bpy
from mathutils import Vector


ROOT = Path(__file__).resolve().parents[2]
OUT = ROOT / "assets" / "blender"
RNG = random.Random(8727)


def material(name, color, roughness=0.75, scale=15, bump=0.035, tint=0.24, metal=0):
    mat = bpy.data.materials.new(name)
    mat.diffuse_color = (*color, 1)
    mat.use_nodes = True
    nodes, links = mat.node_tree.nodes, mat.node_tree.links
    shader = nodes.get("Principled BSDF")
    shader.inputs["Base Color"].default_value = (*color, 1)
    shader.inputs["Roughness"].default_value = roughness
    shader.inputs["Metallic"].default_value = metal
    if bump:
        coord = nodes.new("ShaderNodeTexCoord")
        noise = nodes.new("ShaderNodeTexNoise")
        noise.inputs["Scale"].default_value = scale
        noise.inputs["Detail"].default_value = 4
        links.new(coord.outputs["Object"], noise.inputs["Vector"])
        ramp = nodes.new("ShaderNodeValToRGB")
        for idx, factor in enumerate((1 - tint, 1 + tint)):
            ramp.color_ramp.elements[idx].color = (*(c * factor for c in color), 1)
        links.new(noise.outputs["Fac"], ramp.inputs["Fac"])
        links.new(ramp.outputs["Color"], shader.inputs["Base Color"])
        relief = nodes.new("ShaderNodeBump")
        relief.inputs["Strength"].default_value = 0.42
        relief.inputs["Distance"].default_value = bump
        links.new(noise.outputs["Fac"], relief.inputs["Height"])
        links.new(relief.outputs["Normal"], shader.inputs["Normal"])
    return mat


def collection(name):
    result = bpy.data.collections.new(name)
    bpy.context.scene.collection.children.link(result)
    return result


def put(obj, mat=None):
    for source in list(obj.users_collection):
        source.objects.unlink(obj)
    GROUP.objects.link(obj)
    if mat:
        obj.data.materials.append(mat)
    return obj


def mesh(name, verts, faces, mat, bevel=0):
    data = bpy.data.meshes.new(name)
    data.from_pydata(verts, [], faces)
    data.update()
    obj = bpy.data.objects.new(name, data)
    GROUP.objects.link(obj)
    data.materials.append(mat)
    if bevel:
        mod = obj.modifiers.new("Edge wear", "BEVEL")
        mod.width, mod.segments = bevel, 2
        obj.modifiers.new("Face normals", "WEIGHTED_NORMAL").keep_sharp = True
    return obj


def box(name, pos, size, mat, bevel=0.015):
    a, b, c = (s / 2 for s in size)
    verts = [(-a,-b,-c),(a,-b,-c),(a,b,-c),(-a,b,-c),
             (-a,-b,c),(a,-b,c),(a,b,c),(-a,b,c)]
    obj = mesh(name, verts, [(3,2,1,0),(4,5,6,7),(0,1,5,4),(1,2,6,5),(2,3,7,6),(3,0,4,7)], mat, bevel)
    obj.location = pos
    return obj


def tube(name, points, radius, mat, smooth=False):
    data = bpy.data.curves.new(name, "CURVE")
    data.dimensions = "3D"
    data.bevel_depth = radius
    data.bevel_resolution = 3
    spline = data.splines.new("BEZIER" if smooth else "POLY")
    if smooth:
        spline.bezier_points.add(len(points) - 1)
        for bp, point in zip(spline.bezier_points, points):
            bp.co = point
            bp.handle_left_type = bp.handle_right_type = "AUTO"
    else:
        spline.points.add(len(points) - 1)
        for bp, point in zip(spline.points, points):
            bp.co = (*point, 1)
    obj = bpy.data.objects.new(name, data)
    GROUP.objects.link(obj)
    data.materials.append(mat)
    return obj


def lathe(name, x, y, z, profile, mat):
    count = 20
    verts = [(r * math.cos(i * math.tau / count), r * math.sin(i * math.tau / count), h)
             for h, r in profile for i in range(count)]
    faces = [(j*count+i, j*count+(i+1)%count, (j+1)*count+(i+1)%count, (j+1)*count+i)
             for j in range(len(profile)-1) for i in range(count)]
    obj = mesh(name, verts, faces, mat)
    obj.location = x, y, z
    for poly in obj.data.polygons:
        poly.use_smooth = True
    return obj


def letters(name, body, pos, size, mat):
    data = bpy.data.curves.new(name, "FONT")
    data.body, data.align_x, data.size = body, "CENTER", size
    data.extrude = 0.0015
    obj = bpy.data.objects.new(name, data)
    GROUP.objects.link(obj)
    obj.rotation_euler.x = math.pi / 2
    obj.location = pos
    data.materials.append(mat)
    return obj


def ribbon(name, x, y, spring, radius, width, depth, mat):
    verts, faces = [], []
    for i in range(21):
        a = i * math.pi / 20
        for r, dy in ((radius, -depth), (radius + width, -depth), (radius + width, 0), (radius, 0)):
            verts.append((x + r * math.cos(a), y + dy, spring + r * math.sin(a)))
        if i:
            for k in range(4):
                faces.append(((i-1)*4+k, (i-1)*4+(k+1)%4, i*4+(k+1)%4, i*4+k))
    return mesh(name, verts, faces, mat, 0.006)


def window(x, z, radius, height, frame, grille=False):
    spring = z + height - radius
    arc = [(x + radius * math.cos(i * math.pi / 24), -0.193, spring + radius * math.sin(i * math.pi / 24))
           for i in range(25)]
    verts = [(x-radius,-0.193,z),(x+radius,-0.193,z)] + arc
    mesh("Recess glazing", verts, [tuple(range(len(verts)))], GLASS)
    ribbon("Moulded arch", x, -0.205, spring, radius, .105, .075, frame)
    for dx in (-radius-.051, radius+.051):
        box("Window jamb", (x+dx,-.243,(z+spring)/2), (.105,.075,spring-z), frame)
    box("Sill", (x,-.27,z), (2*radius+.28,.29,.11), frame)
    box("Transom", (x,-.218,spring), (2*radius,.085,.047), frame)
    for dx in (-.48, 0, .48):
        h = spring - z + radius * math.sqrt(1-dx*dx)
        box("Mullion", (x+dx*radius,-.215,z+h/2), (.026,.068,h), METAL if grille else frame, .005)
    if grille:
        for zz in (z+.23, z+.47, z+.71):
            box("Wrought grille", (x,-.273,zz), (2*radius,.025,.018), METAL, .003)
            for dx in (-.55, 0, .55):
                tube("Grille lozenge", [(x+radius*dx+a,-.295,zz+b)
                     for a,b in ((0,.095),(.065,0),(0,-.095),(-.065,0),(0,.095))], .009, METAL)


def facade(x, width, height, plaster, bands):
    box("Building shell", (x,2.34,height/2), (width,4.7,height), plaster, .038)
    box("Stone plinth", (x,-.04,.32), (width+.026,.19,.49), MASONRY, .012)
    box("Roof shadow course", (x,-.04,height-.53), (width+.065,.27,.14), bands)
    box("Roof coping", (x,2.31,height), (width+.12,4.95,.16), bands, .024)
    for side in (-1,1):
        xx = x + side*(width/2-.17)
        box("Vertical pilaster", (xx,-.085,height*.51), (.28,.15,height-.67), bands)


def plant(x, y, z, height, spread, name):
    verts, faces, choices = [], [], []
    tube(name+" trunk", [(x,y,z),(x+.02,y,z+height*.52),(x-.04,y+.03,z+height)], .018*height, WOOD, True)
    for i in range(13):
        a = i * 2.39996
        f = i / 13
        tx, ty, tz = x+math.cos(a)*spread*(1-.55*f), y+math.sin(a)*spread*(1-.55*f), z+height*(.47+.55*f)
        tube(name+" twig", [(x,y,z+height*(.25+.57*f)), (tx,ty,tz)], .005*height, WOOD)
        for j in range(65):
            q = .23 + .77 * (j+RNG.random())/65
            cx,cy,cz = x+(tx-x)*q, y+(ty-y)*q, z+height*(.25+.57*f)+(tz-z-height*(.25+.57*f))*q
            cx += RNG.uniform(-.14,.14)*height
            cy += RNG.uniform(-.14,.14)*height
            cz += RNG.uniform(-.08,.13)*height
            angle = a+j*2.4
            length = RNG.uniform(.04,.087)*min(height, 1.65)
            ux,uy = math.cos(angle)*length, math.sin(angle)*length
            vx,vy = -uy*.34, ux*.34
            k = len(verts)
            bend = RNG.uniform(-.46,.46)*length
            verts += [(cx-ux*.48,cy-uy*.48,cz-bend*.5),
                      (cx-ux*.19+vx*.69,cy-uy*.19+vy*.69,cz-bend*.2),
                      (cx+ux*.16+vx,cy+uy*.16+vy,cz+bend*.16),
                      (cx+ux*.54,cy+uy*.54,cz+bend),
                      (cx+ux*.16-vx,cy+uy*.16-vy,cz+bend*.16),
                      (cx-ux*.19-vx*.69,cy-uy*.19-vy*.69,cz-bend*.2),
                      (cx,cy,cz+.085*length)]
            faces += [(k+n,k+(n+1)%6,k+6) for n in range(6)]
            choices.extend([RNG.randrange(3)]*6)
    obj = mesh(name+" leaves", verts, faces, LEAVES[0])
    for mat in LEAVES[1:]:
        obj.data.materials.append(mat)
    for poly, idx in zip(obj.data.polygons, choices):
        poly.material_index = idx
        poly.use_smooth = True


def asphalt(mat):
    nodes, links = mat.node_tree.nodes, mat.node_tree.links
    shader = nodes.get("Principled BSDF")
    coords = nodes.get("Texture Coordinate").outputs["Object"]
    texture = nodes.new("ShaderNodeTexNoise")
    texture.inputs["Scale"].default_value = 1.25
    texture.inputs["Detail"].default_value = 6
    links.new(coords, texture.inputs["Vector"])
    patches = nodes.new("ShaderNodeValToRGB")
    for element, (position, color) in zip(patches.color_ramp.elements, (
        (.31,(.059,.054,.050,1)), (.69,(.229,.187,.145,1))
    )):
        element.position, element.color = position, color
    links.new(texture.outputs["Fac"], patches.inputs["Fac"])
    grains = nodes.new("ShaderNodeMixRGB")
    grains.blend_type = "MULTIPLY"
    grains.inputs[0].default_value = .42
    links.new(patches.outputs["Color"], grains.inputs[1])
    links.new(nodes.get("Noise Texture").outputs["Fac"], grains.inputs[2])
    links.new(grains.outputs[0], shader.inputs["Base Color"])


def road_mark(name, x, y, a, b, mat, sides=18, height=-.026):
    verts = [(x, y, height)]
    for i in range(sides):
        angle = math.tau*i/sides
        jitter = RNG.uniform(.78,1.18)
        verts.append((x+a*math.cos(angle)*jitter, y+b*math.sin(angle)*jitter, height))
    mesh(name, verts, [(0, i+1, (i+1)%sides+1) for i in range(sides)], mat)


def bicycle(x, y, z, rubber, frame, chrome):
    def profile(name, coords, radius, mat, smooth=False):
        return tube(name, [(x+a,y+b,z+c) for a,b,c in coords], radius, mat, smooth)

    for axle in (-.54,.54):
        for radius, thickness, mat in ((.315,.023,rubber),(.29,.01,chrome)):
            profile("Bicycle wheel hoop", [(axle+radius*math.cos(i*math.tau/48),0,
                    .33+radius*math.sin(i*math.tau/48)) for i in range(49)],thickness,mat)
        profile("Bicycle hub", [(axle,-.06,.33),(axle,.06,.33)], .025, chrome)
        for i in range(16):
            angle = i*math.tau/16
            profile("Bicycle spoke", [(axle,(-1)**i*.045,.33),
                    (axle+.284*math.cos(angle),0,.33+.284*math.sin(angle))], .0028, chrome)
    crank, saddle, head = (-.06,0,.32), (-.23,0,.79), (.34,0,.75)
    profile("Step-through bicycle frame", [(-.54,0,.33),crank,saddle,(-.54,0,.33)], .019, frame)
    profile("Curved down tube", [crank,(.13,0,.43),(.27,0,.58),head], .026, frame, True)
    profile("Step-through upper brace", [(-.2,0,.58),(.13,0,.55),head], .015, frame, True)
    for side in (-1,1):
        profile("Bicycle fork blade", [head,(.38,side*.038,.56),(.54,side*.043,.33)], .014, frame, True)
        profile("Bicycle crank", [(-.06,0,.32),(-.06,side*.077,.32),(-.06+side*.11,side*.092,.3)], .009, chrome)
        box("Bicycle pedal",(x-.06+side*.11,y+side*.12,z+.3),(.09,.064,.022),rubber,.004)
    profile("Saddle post", [saddle,(-.263,0,.9)], .014, chrome)
    box("Worn bicycle saddle", (x-.277,y,z+.915),(.235,.126,.042),rubber,.019)
    profile("Bicycle headset", [(.31,0,.68),head,(.30,0,.98)], .02, chrome)
    profile("Swept handlebars", [(.26,-.26,.99),(.35,-.17,1.02),(.30,0,.99),
            (.35,.17,1.02),(.26,.26,.99)], .012, chrome, True)
    for side in (-1,1):
        profile("Rubber handlebar grip", [(.27,side*.24,1.0),(.23,side*.31,.98)], .02,rubber)
    profile("Bicycle stand", [(-.14,0,.38),(-.29,-.15,.031)], .009, chrome)
    box("Delivery bicycle rack", (x-.51,y,z+.721),(.47,.24,.026),frame,.009)
    for side in (-1,1):
        profile("Rack stay", [(-.7,side*.093,.713),(-.54,side*.053,.33)], .01,chrome)
    box("Delivery crate bottom", (x-.54,y,z+.743),(.39,.27,.033),WOOD)
    for layer in range(3):
        level = z+.779+layer*.049
        for side in (-1,1):
            box("Delivery crate slat", (x-.54,y+side*.135,level),(.39,.018,.037),WOOD,.004)
            box("Delivery crate end", (x-.54+side*.19,y,level),(.018,.253,.037),WOOD,.004)


def light(name, kind, loc, power, color, size):
    data = bpy.data.lights.new(name, kind)
    data.energy, data.color = power, color
    if kind == "AREA":
        data.shape, data.size = "DISK", size
    elif kind == "POINT":
        data.shadow_soft_size = size
    else:
        data.angle = size
    obj = bpy.data.objects.new(name, data)
    GROUP.objects.link(obj)
    obj.location = loc
    return obj


def aim(obj, at):
    obj.rotation_euler = (Vector(at)-obj.location).to_track_quat("-Z", "Y").to_euler()


def camera(name, loc, at, focal):
    data = bpy.data.cameras.new(name)
    data.lens = focal
    obj = bpy.data.objects.new(name, data)
    GROUP.objects.link(obj)
    obj.location = loc
    aim(obj, at)
    return obj


def build():
    global GROUP, MASONRY, GLASS, METAL, WOOD, LEAVES
    sand = material("Limewash | wheat", (.46,.32,.19), scale=14, tint=.36)
    ivory = material("Limewash | dust", (.58,.48,.35), scale=17, tint=.32)
    rose = material("Mineral plaster | faded ochre", (.37,.19,.115), scale=22, tint=.34)
    clay = material("Fired terracotta", (.27,.078,.04), scale=21)
    MASONRY = material("Weathered stone", (.27,.22,.16), scale=39)
    brick = [material("Kiln brick %02d"%i, (.21+i*.026,.065+i*.009,.038+i*.005), scale=37) for i in range(5)]
    paving = [material("Paving %02d"%i, (.25+i*.019,.212+i*.016,.166+i*.014), scale=57) for i in range(6)]
    road = material("Dust-bound asphalt", (.145,.13,.114), scale=82, bump=.022, tint=.42)
    asphalt(road)
    gutter = material("Road gutter deposit", (.105,.091,.075), scale=49)
    patch = material("Re-laid chipseal", (.087,.079,.071), scale=104, bump=.019, tint=.5)
    damp = material("Damp asphalt after street washing", (.059,.052,.045), .36, scale=54, bump=.011)
    water = material("Thin standing water", (.037,.031,.024), .17, scale=5, bump=.003)
    street_paint = material("Faded lime road paint", (.48,.427,.338), scale=112, bump=.01, tint=.47)
    dark = material("Shaded mortar", (.075,.054,.04), scale=32)
    teal = material("Chipped painted timber | peacock", (.045,.139,.12), scale=28, bump=.017, tint=.52)
    teal_dark = material("Painted timber | shadow", (.028,.075,.062), scale=24)
    METAL = material("Blackened iron", (.063,.052,.036), .36, scale=46, metal=.72)
    brass = material("Oxidised brass", (.48,.27,.084), .38, scale=44, metal=.53)
    WOOD = material("Old acacia wood", (.194,.082,.032), scale=33)
    GLASS = material("Dim reflective window glass", (.054,.078,.07), .19, bump=0, metal=.5)
    fabric = material("Canvas | tea green", (.112,.20,.156), .91, scale=116, bump=.012)
    stripe = material("Canvas | flax", (.58,.47,.316), .91, scale=100, bump=.012)
    paint = material("Hand-lettered cream", (.91,.77,.51), bump=0)
    glow = material("Warm etched lamp glass", (.84,.46,.17), .29, bump=0)
    shader = glow.node_tree.nodes.get("Principled BSDF")
    shader.inputs["Emission Color"].default_value = (1,.49,.19,1)
    shader.inputs["Emission Strength"].default_value = 2
    LEAVES = [material("Leaves | %d"%i,c,.68,scale=68,bump=.009)
              for i,c in enumerate(((.078,.162,.032),(.106,.218,.052),(.19,.253,.057)))]

    GROUP = collection("01 | Nahrabad Lane and footway")
    box("Continuous asphalt road", (0,-4.52,-.14), (52,8.6,.22), road, .03)
    box("Paving foundation", (0,-.91,.01), (52,1.82,.18), dark)
    box("Opposite footway", (0,-8.57,.035), (52,1.8,.2), MASONRY)
    box("Drainage channel", (0,-1.93,-.024), (50,.25,.025), gutter)
    for i in range(63):
        x = (i-31)*.76
        box("Cut curb", (x,-1.79,.077), (.744,.23,.23), RNG.choice(paving))
        for j in range(4):
            tile = box("Stone flag", (x+(j%2)*.36,-.20-j*.435,.116+RNG.uniform(-.009,.006)),
                       (.735,.423,.069), RNG.choice(paving), .011)
            tile.rotation_euler.z = RNG.uniform(-.007,.007)
    for x in (-8.7,1.6,7.7,14.1):
        box("Drain grate seat", (x,-1.95,-.002), (.49,.31,.02), METAL)
        for i in range(9):
            box("Drain slit", (x-.195+i*.049,-1.95,.011), (.022,.233,.009), gutter, .002)
    for x,y,a,b in ((-3.6,-4.5,2.14,.81),(6.29,-4.76,1.65,.62),
                    (12.81,-6.62,2.1,.4),(17.1,-3.9,1.62,.65)):
        road_mark("Asymmetric resurfaced asphalt", x,y,a,b,patch)
    for x,y,a,b in ((2.85,-2.22,1.37,.34),(10.16,-2.38,1.5,.43),
                    (-3.89,-2.00,.71,.22),(16.21,-2.21,.81,.35)):
        road_mark("Water stain", x,y,a,b,damp, height=-.022)
        road_mark("Standing water at curb edge", x+.08,y,a*.69,b*.65,water, height=-.019)
    for x in (5.1,9.1,13.1,17.1,21.1):
        for i in range(7):
            dx = i*.16
            a, b = RNG.uniform(.057,.085), RNG.uniform(.039,.047)
            if RNG.random() > .11:
                road_mark("Worn centre lane paint",x+dx,-5.31+RNG.uniform(-.013,.013),
                          a,b,street_paint, sides=8, height=-.018)
    for y in (-3.16,-4.19,-5.22,-6.25,-7.28):
        road_mark("Eroded junction marking", 22.37,y,.13,.35,street_paint, sides=10, height=-.019)
    for x,y in [(-9,-4.2),(-4.7,-2.8),(2,-4.4),(5.1,-2.08),(11,-2.12),(14,-4.9)]:
        points = [(x+i*.125,y+i*.065+RNG.uniform(-.055,.055),-.028) for i in range(11)]
        tube("Set asphalt seam", points, .009, dark)
        for i in (3,8):
            xx, yy, zz = points[i]
            tube("Branch in asphalt seam", [(xx,yy,zz),(xx+.116,yy-.085,zz),
                 (xx+.2,yy-.19,zz),(xx+.35,yy-.32,zz)], .005, dark)
    for i in range(175):
        x, y = RNG.uniform(-15,27), -2.0-RNG.expovariate(5)
        h = RNG.uniform(.008,.037)
        mesh("Curb grit", [(x-h,y,-.029),(x,y+h,-.029),(x+h,y,-.029),
             (x,y-h,-.029),(x,y,-.029+h*.51)],[(0,1,4),(1,2,4),(2,3,4),(3,0,4)],
             RNG.choice(paving))

    GROUP = collection("02 | Courtyard house • 17")
    facade(-4,5.9,6.55,sand,ivory)
    for h in (2.88,3.02,5.77,6.28):
        box("Plaster stringcourse", (-4,-.149,h), (5.79,.18,.073), ivory)
    for x in (-5.52,-4,-2.48):
        window(x,3.56,.45,1.65,ivory,True)
        box("Painted spandrel", (x,-.178,3.27), (1.11,.055,.24), teal_dark, .012)
        for k in range(7):
            lozenge = box("Painted spandrel inlay",(x+(k-3)*.132,-.209,3.27),(.06,.012,.06),brass,.002)
            lozenge.rotation_euler.y = .7854
    window(-5.49,.82,.59,1.44,ivory,True)
    box("Teak door", (-2.62,-.181,1.35), (1.36,.11,2.36), teal_dark)
    box("Recessed stone threshold", (-2.62,-.41,.199), (1.52,.56,.12), MASONRY)
    for x in (-3.31,-1.93):
        box("Doorway surround", (x,-.218,1.39), (.124,.21,2.42), ivory)
    box("Door lintel", (-2.62,-.224,2.62), (1.52,.24,.13), ivory)
    for k in range(12):
        box("Door plank", (-3.25+k*.114,-.247,1.39), (.109,.045,2.19), teal, .006)
    for side in (-1,1):
        for z in (.77,1.85):
            x = -2.62+side*.335
            for dx in (-.257,.257):
                box("Door panel vertical", (x+dx,-.273,z), (.037,.037,.86), teal_dark, .004)
            for dz in (-.413,.413):
                box("Door panel rail", (x,-.273,z+dz), (.55,.037,.037), teal_dark, .004)
        tube("Ring handle", [(-2.62+side*.091+.044*math.cos(i*math.tau/24),-.309,1.22+.044*math.sin(i*math.tau/24))
             for i in range(25)], .009, brass)
    box("House number enamel", (-1.54,-.143,2.2), (.32,.04,.2), teal_dark)
    letters("House number", "17", (-1.54,-.167,2.145), .135, paint)

    GROUP = collection("03 | Canal Lane Tea House")
    facade(2.23,6.52,5.65,rose,ivory)
    for row in range(11):
        for k in range(20):
            x = -.75+k*.313+(row%2)*.156
            if x < 5.32:
                box("Hand-laid facade brick", (x,-.133,3.16+row*.19), (.303,.09,.174), RNG.choice(brick), .011)
    for x in (.41,2.23,4.07):
        window(x,3.64,.49,1.35,ivory,True)
    for level, width in ((5.21,.17),(5.32,.09),(5.47,.065)):
        box("Cafe cornice", (2.23,-.15,level), (6.37,.24,width), ivory)
    for k in range(30):
        box("Cafe dentil", (-.714+k*.204,-.221,5.29), (.085,.15,.121), ivory, .007)
    box("Peacock fascia frame", (2.23,-.248,2.94), (6.10,.18,.65), WOOD)
    box("Peacock fascia", (2.23,-.35,2.94), (6.02,.085,.56), teal_dark)
    for z in (2.71,3.185):
        box("Brass signage rule", (2.23,-.402,z), (5.81,.016,.015), brass, .003)
    letters("Canal Lane cafe lettering", "CANAL LANE TEA HOUSE", (2.23,-.404,2.91), .284, paint)
    letters("Place lettering", "NAHRABAD  /  REPUBLIC OF DARYASTAN", (2.23,-.404,2.763), .102, paint)
    for x in (-.59,1.16,3.03,5.03):
        box("Cafe shopfront post", (x,-.202,1.43), (.17,.22,2.44), teal)
    for x,width in ((.28,1.57),(2.10,1.7),(4.03,1.84)):
        box("Shop glazing", (x,-.161,1.60), (width,.09,1.91), GLASS)
        box("Shopfront head", (x,-.246,2.57), (width,.15,.10), teal)
        for dx in (-width*.47,0,width*.47):
            box("Glazing bar", (x+dx,-.237,1.59), (.06,.14,1.94), teal)
        for z in (.66,1.75,2.24):
            box("Shopfront rail", (x,-.26,z), (width,.16,.055), teal)
        box("Kickboard", (x,-.208,.433), (width,.13,.42), teal_dark)
    for x,z in ((.27,1.91),(4.05,1.94)):
        box("Painted menu card", (x,-.224,z), (.42,.015,.239), teal_dark)
        letters("Menu card", "CHAI", (x,-.242,z-.04), .112, paint)
    box("Cafe entrance step", (2.10,-.448,.184), (1.73,.55,.11), MASONRY)
    for k in range(29):
        x = -.672+k*.207
        coords = [(x,-.33,2.66),(x+.208,-.33,2.66),(x+.208,-.84,2.5),(x,-.84,2.5),
                  (x,-1.31,2.27),(x+.208,-1.31,2.27),(x+.208,-1.335,2.15),(x,-1.335,2.15),
                  (x+.104,-1.342,2.112)]
        mesh("Stitched canvas awning",coords,[(0,1,2,3),(3,2,5,4),(4,5,6,8,7)],stripe if k%4==2 else fabric)
    tube("Awning hem rod", [(-.70,-1.318,2.274),(5.37,-1.318,2.274)], .021, METAL)
    for x in (-.65,2.23,5.28):
        tube("Awning iron bracket", [(x,-.171,2.15),(x,-.34,2.15),(x,-1.27,2.28)], .014, METAL)
    for x in (-.34,4.78):
        tube("Lamp arm", [(x,-.21,2.51),(x,-.43,2.51),(x,-.47,2.43)], .023, METAL, True)
        lathe("Lamp cap", x,-.48,2.41,[(0,.112),(.035,.097),(.085,.039)],METAL)
        lathe("Lamp glass", x,-.48,2.24,[(0,.062),(.17,.095)],glow)
        lathe("Lamp lower rim", x,-.48,2.22,[(0,.061),(.022,.072)],METAL)

    GROUP = collection("04 | Neighbouring roofs and lane depth")
    for x,w,h,m,b in ((-9.36,4.72,5.26,rose,sand),(-14.35,5.15,6.15,ivory,MASONRY),
                     (7.93,4.72,6.67,ivory,sand),(12.53,4.37,5.94,sand,MASONRY),
                     (17.06,4.61,7.18,rose,ivory),(21.8,4.7,5.89,ivory,sand)):
        facade(x,w,h,m,b)
        for dx in (-w*.24,w*.24):
            window(x+dx,h-2.3,.51,1.49,b,True)
        if x > 5:
            window(x,.72,.66,1.75,teal_dark,True)
            lathe("Rooftop tank", x+.45,.85,h+.09,[(0,.31),(.14,.43),(.74,.43),(.84,.34),(.85,0)],METAL)
        box("Utility exhaust stack", (x-1,1.13,h+.22), (.31,.42,.68), m, .03)
    for x in (8.2,15.6,23.3):
        tube("Galvanised downpipe",[(x,-.262,.20),(x,-.28,4.89),(x+.10,-.275,5.06),(x+.10,-.14,5.20)],.036,METAL)
    for x in (-10.8,10.78,23.2):
        tube("Street power pole", [(x,-1.55,.15),(x,-1.55,6.94)],.075,WOOD)
        box("Crossarm", (x,-1.55,6.86), (1.27,.095,.115), WOOD)
        for dx in (-.49,.49):
            lathe("Ceramic insulator",x+dx,-1.55,6.91,[(0,.04),(.035,.068),(.085,.052),(.12,.031)],ivory)
    for dx in (-.49,.49):
        tube("Overhead service wire",[(x+dx,-1.55,z) for x,z in
             ((-10.8,7.01),(-5.4,6.1),(0,5.8),(5.4,6.13),(10.78,7.01),(17.0,6.26),(23.2,7.01))],.013,METAL,True)
    tube("Facade service wire",[(-14,-.268,5.17),(-8,-.291,4.88),(-2,-.317,5.1),(3,-.328,5.09),(8,-.307,4.96),(14,-.29,5.26)],.011,METAL,True)
    box("Courtyard return wall", (20.51,-9.48,1.24), (21,.36,2.48), rose, .025)
    box("Courtyard return wall cap", (20.51,-9.48,2.5), (21.15,.49,.17), clay)
    box("Distant end building", (29.4,-5.11,3.71), (6.5,15,7.42), sand, .046)
    box("End building parapet", (29.4,-5.11,7.45), (6.6,15.2,.19), ivory)
    for z in (2.4,4.7,6.8):
        box("End building floor band", (26.12,-5.11,z), (.27,15.2,.11), ivory)
    for y in (-1.1,-3.36,-5.64,-7.75,-9.7):
        box("Distant window recess", (26.14,y,3.85), (.12,1.06,1.35), teal_dark)
        for z in (3.18,4.53):
            box("Distant window lintel", (26.042,y,z), (.18,1.18,.11), ivory)
        for dy in (-.53,0,.53):
            box("Distant window bar", (26.038,y+dy,3.84), (.083,.067,1.45), ivory)
    for y in (-3.93,-6.24,-8.52):
        box("Far shopfront backing", (26.08,y,1.27), (.16,1.96,2.34), METAL)
        box("Far shopfront glazing", (25.982,y,1.28), (.07,1.76,1.83), GLASS)
        for dy in (-.87,0,.87):
            box("Far shopfront mullion", (25.922,y+dy,1.31), (.11,.079,1.99), teal_dark)
        for z in (.42,1.18,2.12):
            box("Far shopfront rail", (25.912,y,z), (.13,1.84,.063), teal_dark)
    box("Distant shop fascia", (25.95,-6.22,2.54), (.18,7.0,.51), rose)
    sign_y = [-8.82,-3.63]
    for i, label in enumerate(("CANAL LANE", "REPAIRS")):
        sign = letters("End block shop sign", label, (25.844,sign_y[i],2.454), .165,paint)
        sign.rotation_euler.z = -math.pi/2
    box("Far junction apron", (29.4,-4.52,-.14), (10,9.8,.21), road)

    GROUP = collection("05 | Café furniture and roadside planting")
    for x,y,sz in ((-5.69,-.72,1.05),(-1.19,-.69,1.19),(.06,-.71,.75),(5.33,-.82,1.26),
                   (9.04,-.89,1.32),(12.16,-2.47,2.4),(16.3,-7.87,4.25),(24.1,-7.87,3.7)):
        lathe("Turned clay planter",x,y,.148,[(0,.17*sz),(.055,.21*sz),(.31*sz,.29*sz),
              (.36*sz,.295*sz),(.368*sz,.25*sz),(.335*sz,.243*sz)],clay)
        lathe("Planter soil",x,y,.142,[(.331*sz,.248*sz),(.332*sz,0)],dark)
        plant(x,y,.148+.334*sz,.82*sz,.33*sz,"Courtyard shrub")
    for x,y in ((.98,-1.18),(4.28,-1.21)):
        lathe("Bistro table stem",x,y,.16,[(0,.24),(.044,.23),(.06,.053),(.55,.032),(.59,.112)],METAL)
        lathe("Circular table top",x,y,.16,[(.58,0),(.58,.30),(.586,.32),(.626,.32),(.633,.30),(.633,0)],WOOD)
        for dx in (-.38,.4):
            cx,cy=x+dx,y-.24
            lathe("Cane stool seat",cx,cy,.53,[(0,0),(0,.16),(.013,.172),(.047,.169),(.05,0)],WOOD)
            for i in range(3):
                a=i*math.tau/3
                tube("Stool bent leg",[(cx+.13*math.cos(a),cy+.13*math.sin(a),.55),
                     (cx+.19*math.cos(a),cy+.19*math.sin(a),.15)],.018,METAL)
        lathe("Chai saucer",x+.09,y-.063,.793,[(0,0),(0,.061),(.008,.078),(.014,.073),(.011,0)],ivory)
        lathe("Chai cup",x+.09,y-.063,.803,[(0,.028),(.012,.039),(.076,.048),(.08,.044),(.018,.028)],paint)
        tube("Cup handle",[(x+.135+dx,y-.063,.842+dz) for dx,dz in
             ((0,-.023),(.026,-.017),(.032,.009),(.018,.024),(0,.026))],.006,paint,True)
    px,py=2.99,-1.42
    box("Sidewalk chalkboard",(px,py,.591),(.441,.035,.66),teal_dark)
    for dx in (-.233,.233):
        tube("Menu board leg",[(px+dx,py,.15),(px+dx,py,.94),(px+dx,py+.23,.15)],.024,WOOD)
    for z in (.278,.9):
        box("Menu board frame",(px,py,z),(.49,.053,.05),WOOD)
    for label,z,size in (("TODAY",.795,.081),("KARAK CHAI",.665,.051),("CARDAMOM",.55,.052),("& MILK",.468,.047),("—  •  —",.355,.055)):
        letters("Chalk | "+label,label,(px,py-.021,z),size,paint)

    GROUP = collection("06 | Street fixtures and delivery bicycle")
    rubber = material("Bicycle sidewall rubber", (.038,.032,.028), .78, scale=93, bump=.008)
    chrome = material("Dull nickel plate", (.31,.29,.25), .27, scale=91, bump=.008, metal=.78)
    bicycle(6.52,-1.39,.153,rubber,teal_dark,chrome)
    for x,y in ((7.61,-.79),(19.87,-8.34)):
        lathe("Corrugated municipal litter bin",x,y,.153,[(0,.147),(.071,.172),(.21,.181),
              (.60,.208),(.652,.208),(.669,.183)],METAL)
        lathe("Recessed bin mouth",x,y,.747,[(0,0),(0,.188)],dark)
        for k in range(18):
            a=k*math.tau/18
            tube("Bin raised rib",[(x+r*math.cos(a),y+r*math.sin(a),z)
                 for r,z in ((.173,.235),(.2,.727))],.006,chrome)
    for x,y in ((10.1,-1.43),(20.43,-8.4)):
        lathe("Street lamp pole foot",x,y,.145,[(0,.126),(.08,.134),(.11,.083),(.38,.069),(.41,.052)],METAL)
        tube("Bent street lamp post",[(x,y,.51),(x,y,2.99),(x,y,4.37),
             (x,y-.21,4.84),(x,y-.81,4.94)],.036,METAL,True)
        lathe("Street lamp shade",x,y-.84,4.866,[(0,.15),(.045,.15),(.082,.08),(.098,.025)],METAL)
        lathe("Street lamp diffuser",x,y-.84,4.844,[(0,0),(0,.11),(.03,.134)],glow)
    box("Municipal lane marker",(-1.23,-.177,2.9),(.49,.05,.22),teal_dark)
    letters("Lane marker lettering","CANAL LANE",(-1.23,-.206,2.879),.058,paint)

    GROUP = collection("90 | Cameras and lighting")
    wide = camera("Street | Late afternoon",(-9.7,-8.25,1.72),(1.45,-.16,2.22),30)
    close = camera("Cafe | A seat out front",(-.32,-8.45,2.19),(2.18,-.12,2.07),36)
    sun = light("Late afternoon sun","SUN",(11,-8.3,7.2),3.15,(1,.77,.53),.045)
    aim(sun,(1,0,0))
    world = bpy.context.scene.world
    world.use_nodes = True
    bg = world.node_tree.nodes.get("Background")
    sky = world.node_tree.nodes.new("ShaderNodeTexSky")
    sky.sky_type = "NISHITA"
    sky.sun_disc = False
    sky.sun_elevation, sky.sun_rotation = math.radians(25),math.radians(320)
    sky.dust_density = 1.65
    world.node_tree.links.new(sky.outputs["Color"], bg.inputs["Color"])
    bg.inputs["Strength"].default_value = .20
    practicals = [light("Cafe practical","POINT",(x,-.69,2.27),24,(1,.59,.32),.095) for x in (-.34,4.78)]
    practicals += [light("Street lamp practical","POINT",(x,y,4.77),18,(1,.70,.42),.10)
                   for x,y in ((10.1,-2.27),(20.43,-9.24))]
    air = bpy.data.materials.new("Distance haze from warm masonry")
    air.use_nodes = True
    air.node_tree.nodes.remove(air.node_tree.nodes.get("Principled BSDF"))
    scatter = air.node_tree.nodes.new("ShaderNodeVolumeScatter")
    scatter.inputs["Color"].default_value = (.76,.78,.8,1)
    scatter.inputs["Density"].default_value = .009
    scatter.inputs["Anisotropy"].default_value = .13
    air.node_tree.links.new(scatter.outputs["Volume"],air.node_tree.nodes.get("Material Output").inputs["Volume"])
    box("Far lane atmosphere", (32,-5,6), (35,22,12), air, 0)
    return {"wide":wide,"cafe":close}, sun, bg, practicals


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--shot", choices=("wide","cafe","night","all"), default="all")
    parser.add_argument("--samples", type=int, default=32)
    parser.add_argument("--width", type=int, default=1280)
    parser.add_argument("--output", type=Path, default=OUT)
    args = parser.parse_args(sys.argv[sys.argv.index("--")+1:] if "--" in sys.argv else [])
    bpy.ops.wm.read_factory_settings(use_empty=True)
    scene = bpy.context.scene
    scene.world = bpy.data.worlds.new("Nahrabad atmosphere")
    scene.unit_settings.system = "METRIC"
    cameras, sun, bg, practicals = build()
    scene.render.engine = "CYCLES"
    scene.cycles.samples = args.samples
    scene.cycles.use_denoising = True
    scene.render.resolution_x = args.width
    scene.render.resolution_y = round(args.width * 9 / 16)
    scene.render.resolution_percentage = 100
    scene.render.image_settings.file_format = "PNG"
    scene.view_settings.view_transform = "AgX"
    scene.camera = cameras["wide"]
    args.output.mkdir(parents=True, exist_ok=True)
    bpy.context.preferences.filepaths.save_version = 0
    bpy.ops.wm.save_as_mainfile(filepath=str(args.output / "nahrabad_street.blend"), compress=True)
    for shot in ("wide","cafe","night") if args.shot == "all" else (args.shot,):
        scene.camera = cameras["wide" if shot == "night" else shot]
        if shot == "night":
            sun.data.energy = .12
            sun.data.color = (.43,.60,1)
            bg.inputs["Strength"].default_value = .029
            for practical in practicals:
                practical.data.energy *= 8 if practical.name.startswith("Cafe") else 20
        scene.render.filepath = str(args.output / ("nahrabad_"+shot+".png"))
        bpy.ops.render.render(write_still=True)


if __name__ == "__main__":
    main()
