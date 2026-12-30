import {
    ACESFilmicToneMapping,
    AmbientLight,
    Color,
    DirectionalLight,
    PerspectiveCamera,
    Scene,
    WebGLRenderer,
} from 'three';

export interface Viewport {
    readonly renderer: WebGLRenderer;
    readonly scene: Scene;
    readonly camera: PerspectiveCamera;
    render(): void;
    dispose(): void;
}

export function createViewport(canvas: HTMLCanvasElement): Viewport {
    const renderer = new WebGLRenderer({ canvas, antialias: true });
    renderer.setPixelRatio(Math.min(window.devicePixelRatio, 2));
    renderer.toneMapping = ACESFilmicToneMapping;
    renderer.toneMappingExposure = 1.1;

    const scene = new Scene();
    scene.background = new Color(0x15161a);

    const camera = new PerspectiveCamera(45, 1, 0.1, 100);
    camera.position.set(4.5, 4.0, 6.5);
    camera.lookAt(0, 0, 0);

    const key = new DirectionalLight(0xffffff, 2.2);
    key.position.set(5, 8, 6);
    scene.add(key);

    const fill = new DirectionalLight(0xffffff, 0.8);
    fill.position.set(-6, -3, -5);
    scene.add(fill);

    scene.add(new AmbientLight(0xffffff, 0.55));

    const resize = (): void => {
        const width = canvas.clientWidth;
        const height = canvas.clientHeight;
        if (width === 0 || height === 0) return;
        renderer.setSize(width, height, false);
        camera.aspect = width / height;
        //keep the whole cube in view on narrow screens
        camera.zoom = Math.min(1, camera.aspect);
        camera.updateProjectionMatrix();
    };

    const observer = new ResizeObserver(resize);
    observer.observe(canvas);
    resize();

    return {
        renderer,
        scene,
        camera,
        render: () => renderer.render(scene, camera),
        dispose: () => {
            observer.disconnect();
            renderer.dispose();
        },
    };
}
