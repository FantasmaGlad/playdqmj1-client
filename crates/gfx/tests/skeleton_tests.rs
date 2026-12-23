use playdqmj1_core::formats::g3d::model::{InverseBind, Node};
use playdqmj1_core::formats::g3d::name::ResourceName;
use playdqmj1_core::formats::g3d::sbc::BlendTerm;
use playdqmj1_gfx::{Joint, Mat4, MeshError, Palette, SkeletonBuilder};

const A: Mat4 = Mat4::translation(1.0, 0.0, 0.0);
const B: Mat4 = Mat4::translation(0.0, 10.0, 0.0);

fn joints<const N: usize>(matrices: [Mat4; N]) -> Vec<Joint> {
    let joints = matrices.map(|matrix| Joint {
        position: matrix,
        normal: matrix,
    });
    joints.to_vec()
}

fn both(builder: SkeletonBuilder) -> Result<Palette, MeshError> {
    let mut matrices = Palette::default();
    let skeleton = builder.finish()?;
    skeleton.palette(&[], Mat4::IDENTITY, &mut matrices);
    assert_eq!(matrices.positions.len(), skeleton.matrix_count());
    assert_eq!(matrices.normals.len(), skeleton.matrix_count());
    Ok(matrices)
}

fn palette(builder: SkeletonBuilder) -> Result<Vec<Mat4>, MeshError> {
    both(builder).map(|matrices| matrices.positions)
}

#[test]
fn a_slot_stored_again_gives_another_matrix() -> Result<(), MeshError> {
    let mut builder = SkeletonBuilder::new(joints([A, B]), Vec::new());
    let mut drawn = Vec::new();
    for node in [0, 1] {
        builder.node(node)?;
        builder.store(3);
        for _ in 0..2 {
            builder.begin_shape();
            builder.shape_load(3);
            drawn.push(builder.shape_matrix()?);
        }
    }
    assert_eq!(drawn, [0, 0, 1, 1]);
    assert_eq!(palette(builder)?, [A, A * B]);
    Ok(())
}

#[test]
fn a_shape_scaled_twice_is_not_a_shape_scaled_once() -> Result<(), MeshError> {
    let mut builder = SkeletonBuilder::new(joints([A]), Vec::new());
    builder.node(0)?;
    let mut drawn = Vec::new();
    for factors in [&[2.0, 3.0][..], &[3.0], &[2.0, 3.0]] {
        builder.begin_shape();
        for factor in factors {
            builder.shape_scale([*factor; 3]);
            drawn.push(builder.shape_matrix()?);
        }
    }
    let scaled = |factor| A * Mat4::uniform_scale(factor);
    let matrices = palette(builder)?;
    let expected = [2.0, 6.0, 3.0, 2.0, 6.0].map(scaled);
    assert_eq!(
        drawn
            .iter()
            .map(|index| matrices[usize::from(*index)])
            .collect::<Vec<_>>(),
        expected
    );
    Ok(())
}

#[test]
fn blended_weights_are_parts_of_256() -> Result<(), MeshError> {
    let mut builder = SkeletonBuilder::new(joints([A, B]), vec![Joint::IDENTITY; 2]);
    for (node, stack) in [(0, 1), (1, 2)] {
        builder.node(node)?;
        builder.store(stack);
    }
    let term = |stack, weight| BlendTerm {
        stack,
        node: 0,
        weight,
    };
    builder.blend([term(1, 64), term(2, 192)].into_iter())?;
    builder.begin_shape();
    assert_eq!(builder.shape_matrix(), Ok(0));
    assert_eq!(palette(builder)?, [Mat4::translation(1.0, 7.5, 0.0)]);
    Ok(())
}

#[test]
fn a_skeleton_forgets_the_steps_no_matrix_uses() -> Result<(), MeshError> {
    let mut builder = SkeletonBuilder::new(joints([A, B]), vec![Joint::IDENTITY; 2]);
    builder.node(0)?;
    builder.store(1);
    builder.node(1)?;
    builder.store(2);
    builder.scale(9.0);
    builder.load(1);
    builder.begin_shape();
    builder.shape_load(1);
    builder.shape_scale([2.0; 3]);
    assert_eq!(builder.shape_matrix(), Ok(0));
    builder.node(1)?;
    builder.store(1);
    let skeleton = builder.finish()?;
    assert_eq!(skeleton.operation_count(), 5);
    let mut matrices = Palette::default();
    skeleton.palette(&joints([B]), Mat4::IDENTITY, &mut matrices);
    assert_eq!(matrices.positions, [B * Mat4::uniform_scale(2.0)]);
    Ok(())
}

#[test]
fn a_scale_moves_the_vertices_and_never_turns_the_normals() -> Result<(), MeshError> {
    let turned = Mat4([
        [0.0, 1.0, 0.0, 0.0],
        [-1.0, 0.0, 0.0, 0.0],
        [0.0, 0.0, 1.0, 0.0],
        [0.0, 0.0, 0.0, 1.0],
    ]);
    let stretched = Joint {
        position: turned * Mat4::axis_scale(2.0, 3.0, 5.0),
        normal: turned,
    };
    let bind = Joint {
        position: Mat4::axis_scale(0.5, 0.25, 0.125),
        normal: turned,
    };
    let mut builder = SkeletonBuilder::new(vec![stretched], vec![bind]);
    builder.node(0)?;
    builder.store(1);
    builder.scale(7.0);
    builder.begin_shape();
    builder.shape_scale([1.0, 2.0, 4.0]);
    builder.shape_matrix()?;
    let half = BlendTerm {
        stack: 1,
        node: 0,
        weight: 128,
    };
    builder.blend([half, half].into_iter())?;
    builder.begin_shape();
    builder.shape_matrix()?;
    let matrices = both(builder)?;
    assert_eq!(
        matrices.positions,
        [
            turned * Mat4::axis_scale(14.0, 42.0, 140.0),
            turned * Mat4::axis_scale(1.0, 0.75, 0.625),
        ]
    );
    assert_eq!(matrices.normals, [turned, turned * turned]);
    Ok(())
}

#[test]
fn a_bind_keeps_its_own_turn_for_the_normals() {
    const ONE: i32 = 1 << 12;
    let bind = Joint::of_bind(&InverseBind {
        position: [2, 0, 0, 0, 3, 0, 0, 0, 5, 7, 8, 9].map(|v| v * ONE),
        normal: [0, 1, 0, -1, 0, 0, 0, 0, 1].map(|v| v * ONE),
    });
    let scaled = Mat4::translation(7.0, 8.0, 9.0) * Mat4::axis_scale(2.0, 3.0, 5.0);
    assert_eq!(bind.position, scaled);
    let turned = Mat4([
        [0.0, 1.0, 0.0, 0.0],
        [-1.0, 0.0, 0.0, 0.0],
        [0.0, 0.0, 1.0, 0.0],
        [0.0, 0.0, 0.0, 1.0],
    ]);
    assert_eq!(bind.normal, turned);
}

#[test]
fn a_node_scales_then_turns_then_moves_its_vertices() {
    const ONE: i32 = 1 << 12;
    const ROW: i16 = 1 << 12;
    let joint = Joint::of_node(&Node {
        name: ResourceName::from_padded(b"node"),
        translation: [7, 8, 9].map(|v| v * ONE),
        rotation: [0, ROW, 0, 0, 0, ROW, ROW, 0, 0],
        scale: [2, 3, 5].map(|v| v * ONE),
    });
    for (vertex, expected) in [
        ([1.0, 0.0, 0.0], [7.0, 8.0, 11.0]),
        ([0.0, 1.0, 0.0], [10.0, 8.0, 9.0]),
        ([0.0, 0.0, 1.0], [7.0, 13.0, 9.0]),
    ] {
        assert_eq!(joint.position.transform_point(vertex), expected);
    }
    let turned = Mat4([
        [0.0, 0.0, 1.0, 0.0],
        [1.0, 0.0, 0.0, 0.0],
        [0.0, 1.0, 0.0, 0.0],
        [7.0, 8.0, 9.0, 1.0],
    ]);
    assert_eq!(joint.normal, turned);
}
