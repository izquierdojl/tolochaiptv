---
name: sdd-implement
description: "Implementar las tareas (speckit-implement con sonnet)"
argument-hint: "Tareas o indicaciones (opcional)"
model: sonnet
disable-model-invocation: true
---

Lee `.claude/skills/speckit-implement/SKILL.md` y sigue sus instrucciones completas, como si
se hubiera invocado `/speckit-implement`. No la invoques con la herramienta Skill.

Donde ese fichero diga `$ARGUMENTS`, usa esta entrada del usuario (puede estar vacía):

```text
$ARGUMENTS
```
