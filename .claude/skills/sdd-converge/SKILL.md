---
name: sdd-converge
description: "Añadir como tareas lo que falta por construir (speckit-converge con sonnet)"
argument-hint: "Indicaciones (opcional)"
model: sonnet
context: fork
background: false
disable-model-invocation: true
---

Lee `.claude/skills/speckit-converge/SKILL.md` y sigue sus instrucciones completas, como si
se hubiera invocado `/speckit-converge`. No la invoques con la herramienta Skill.

Donde ese fichero diga `$ARGUMENTS`, usa esta entrada del usuario (puede estar vacía):

```text
$ARGUMENTS
```
