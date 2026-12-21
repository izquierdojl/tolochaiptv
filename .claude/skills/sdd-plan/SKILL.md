---
name: sdd-plan
description: "Planificar la implementación (speckit-plan con opus)"
argument-hint: "Indicaciones de diseño (opcional)"
model: opus
disable-model-invocation: true
---

Lee `.claude/skills/speckit-plan/SKILL.md` y sigue sus instrucciones completas, como si
se hubiera invocado `/speckit-plan`. No la invoques con la herramienta Skill.

Donde ese fichero diga `$ARGUMENTS`, usa esta entrada del usuario (puede estar vacía):

```text
$ARGUMENTS
```
